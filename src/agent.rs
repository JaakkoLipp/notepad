use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

use chrono::Local;
use serde_json::{Value, json};
use smol::channel::{Receiver, Sender, unbounded};

use crate::config::{self, Cli, Config};

pub const SORT_PROMPT: &str = "Sort the journal. Call list_items with view \"inbox\", and list_areas. Each inbox \
item is an entry the user jotted down, and it may hold one thing or several: tasks (something to do), events \
(something that happens at a set time) and notes (a thought, an idea, a reference or anything else). First call \
add_item for every further thing in the entry, with source set to the entry's id. Then call update_item once on \
the entry itself for its main thing. Set on each: kind, a short title in the user's language, a body with the \
details the title leaves out (in the user's words; empty when there are none), an area (reuse an existing one \
when it fits, otherwise a short new one), and due when a date or time is stated or clearly implied. Keep a \
thought whole instead of cutting it into pieces. If an event or timed task belongs on the calendar and a Google \
Calendar tool is available, create the event too. If an item asks to email someone and a Gmail tool is \
available, write a draft and never send it. Reply with one short sentence.";

pub const BRIEF_PROMPT: &str = "Write this morning's news brief. Call news_candidates and pick the 8 stories \
that matter most to this reader. Save the brief with add_item: kind \"brief\", title \"Brief\" and today's \
date, and a markdown body with one paragraph per story: the headline in bold, one or two plain sentences, \
then the outlet as a link. Use web search only when a story needs one more fact. Reply with one short sentence.";

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Session(String),
    Text(String),
    Tool(String),
    Done(Result<(), String>),
}

pub fn header(cfg: &Config) -> String {
    let now = Local::now();
    format!(
        "Context from the user's notepad app:\n- Now: {} (UTC{})\n- About the user: {}\n\
         - Their notebook is the notepad MCP server. Never send email (drafts only), never delete anything, \
         keep titles short, reuse existing areas.\n\n",
        now.format("%A %Y-%m-%d %H:%M"),
        now.format("%:z"),
        cfg.about
    )
}

pub fn start(cfg: &Config, prompt: &str, session: Option<&str>) -> Receiver<Event> {
    spawn(command(cfg, session), cfg.cli, prompt.to_string())
}

pub fn command(cfg: &Config, session: Option<&str>) -> Command {
    let exe = std::env::current_exe().map_or("notepad".into(), |p| p.to_string_lossy().into_owned());
    let mut cmd = match cfg.cli {
        Cli::Claude => {
            let mcp = json!({ "mcpServers": { "notepad": { "command": exe, "args": ["mcp"] } } });
            let mut c = Command::new("claude");
            c.args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]);
            c.arg("--mcp-config").arg(mcp.to_string());
            for (flag, tools) in [("--allowedTools", &cfg.allowed_tools), ("--disallowedTools", &cfg.disallowed_tools)]
            {
                if !tools.is_empty() {
                    c.arg(flag).arg(tools.join(","));
                }
            }
            if let Some(s) = session {
                c.args(["--resume", s]);
            }
            c
        }
        Cli::Codex => {
            let mut c = Command::new("codex");
            c.args(["--search", "-a", "never", "-s", "read-only", "exec", "--json", "--skip-git-repo-check"]);
            c.arg("-c").arg(format!("mcp_servers.notepad.command={}", toml::Value::String(exe)));
            c.args(["-c", r#"mcp_servers.notepad.args=["mcp"]"#]);
            c.args(["-c", r#"mcp_servers.notepad.default_tools_approval_mode="approve""#]);
            if let Some(s) = session {
                c.args(["resume", s]);
            }
            c.arg("-");
            c
        }
    };
    if let Some(dir) = config::db_path().parent() {
        cmd.current_dir(dir);
    }
    cmd
}

pub fn spawn(mut cmd: Command, cli: Cli, prompt: String) -> Receiver<Event> {
    let (tx, rx) = unbounded();
    std::thread::spawn(move || {
        if let Err(e) = stream(&mut cmd, cli, &prompt, &tx) {
            let _ = tx.send_blocking(Event::Done(Err(e)));
        }
    });
    rx
}

fn stream(cmd: &mut Command, cli: Cli, prompt: &str, tx: &Sender<Event>) -> Result<(), String> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", cmd.get_program().to_string_lossy()))?;
    let _ = child.stdin.take().unwrap().write_all(prompt.as_bytes());
    let mut stderr = child.stderr.take().unwrap();
    let stderr = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let mut done = false;
    for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        for event in parse(cli, &line) {
            if !done {
                done = matches!(event, Event::Done(_));
                let _ = tx.send_blocking(event);
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let stderr = stderr.join().unwrap_or_default();
    if done {
        return Ok(());
    }
    Err(stderr.lines().rfind(|l| !l.trim().is_empty()).map_or_else(|| format!("exited with {status}"), Into::into))
}

pub fn parse(cli: Cli, line: &str) -> Vec<Event> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![];
    };
    let s = |path: &str| v.pointer(path).and_then(Value::as_str).map(String::from);
    let event = match cli {
        Cli::Claude => match v["type"].as_str() {
            Some("system") if v["subtype"] == "init" => s("/session_id").map(Event::Session),
            Some("stream_event") if v.pointer("/event/delta/type") == Some(&json!("text_delta")) => {
                s("/event/delta/text").map(Event::Text)
            }
            Some("assistant") => {
                let content = v.pointer("/message/content").and_then(Value::as_array).into_iter().flatten();
                let tools = content
                    .filter(|c| c["type"] == "tool_use")
                    .filter_map(|c| c["name"].as_str())
                    .filter(|name| *name != "ToolSearch");
                return tools.map(|name| Event::Tool(name.rsplit("__").next().unwrap_or(name).into())).collect();
            }
            Some("result") if v["is_error"] == true => {
                Some(Event::Done(Err(s("/result").or(s("/subtype")).unwrap_or_default())))
            }
            Some("result") => Some(Event::Done(Ok(()))),
            _ => None,
        },
        Cli::Codex => match (v["type"].as_str(), v.pointer("/item/type").and_then(Value::as_str)) {
            (Some("thread.started"), _) => s("/thread_id").map(Event::Session),
            (Some("item.started"), Some("mcp_tool_call")) => s("/item/tool").map(Event::Tool),
            (Some("item.started"), Some("web_search")) => Some(Event::Tool("web search".into())),
            (Some("item.completed"), Some("agent_message")) => s("/item/text").map(Event::Text),
            (Some("turn.completed"), _) => Some(Event::Done(Ok(()))),
            (Some("turn.failed"), _) => Some(Event::Done(Err(s("/error/message").unwrap_or_default()))),
            _ => None,
        },
    };
    event.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_stream() {
        let ev = |l| parse(Cli::Claude, l);
        assert_eq!(ev(r#"{"type":"system","subtype":"init","session_id":"s1"}"#), [Event::Session("s1".into())]);
        assert_eq!(
            ev(
                r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}}"#
            ),
            [Event::Text("Hi".into())]
        );
        assert_eq!(
            ev(
                r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hi"},{"type":"tool_use","name":"mcp__notepad__add_item","input":{}}]}}"#
            ),
            [Event::Tool("add_item".into())]
        );
        assert_eq!(
            ev(r#"{"type":"result","subtype":"success","is_error":false,"result":"ok"}"#),
            [Event::Done(Ok(()))]
        );
        assert_eq!(
            ev(r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"boom"}"#),
            [Event::Done(Err("boom".into()))]
        );
    }

    #[test]
    fn codex_stream() {
        let ev = |l| parse(Cli::Codex, l);
        assert_eq!(ev(r#"{"type":"thread.started","thread_id":"t1"}"#), [Event::Session("t1".into())]);
        assert_eq!(
            ev(
                r#"{"type":"item.started","item":{"id":"i","type":"mcp_tool_call","server":"notepad","tool":"add_item","arguments":{},"result":null,"error":null,"status":"in_progress"}}"#
            ),
            [Event::Tool("add_item".into())]
        );
        assert_eq!(
            ev(r#"{"type":"item.completed","item":{"id":"i","type":"agent_message","text":"Done."}}"#),
            [Event::Text("Done.".into())]
        );
        assert_eq!(ev(r#"{"type":"turn.completed","usage":{}}"#), [Event::Done(Ok(()))]);
        assert_eq!(ev(r#"{"type":"turn.failed","error":{"message":"limit"}}"#), [Event::Done(Err("limit".into()))]);
    }

    #[test]
    fn ignores_noise() {
        assert!(parse(Cli::Claude, "Warning: something").is_empty());
        assert!(
            parse(
                Cli::Claude,
                r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"ToolSearch","input":{}}]}}"#
            )
            .is_empty()
        );
        assert!(
            parse(Cli::Codex, r#"{"type":"item.updated","item":{"id":"i","type":"todo_list","items":[]}}"#).is_empty()
        );
        assert!(parse(Cli::Codex, r#"{"type":"error","message":"Reconnecting... 1/5"}"#).is_empty());
    }

    #[test]
    fn missing_binary_reports_error() {
        let rx = spawn(Command::new("/nonexistent/claude"), Cli::Claude, "hi".into());
        assert!(matches!(rx.recv_blocking().unwrap(), Event::Done(Err(_))));
    }

    #[test]
    fn exit_without_result_reports_error() {
        let mut c = Command::new("sh");
        c.args(["-c", "cat >/dev/null; echo oops >&2; exit 3"]);
        assert_eq!(spawn(c, Cli::Claude, "hi".into()).recv_blocking().unwrap(), Event::Done(Err("oops".into())));
    }
}
