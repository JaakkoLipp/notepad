use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cli {
    Claude,
    Codex,
}

impl Cli {
    pub fn name(self) -> &'static str {
        match self {
            Cli::Claude => "Claude",
            Cli::Codex => "Codex",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    pub cli: Cli,
    pub about: String,
    pub allowed_tools: Vec<String>,
    pub disallowed_tools: Vec<String>,
    pub feeds: Vec<String>,
}

const DEFAULT: &str = r#"# The AI runs through your own subscription CLI: "claude" or "codex".
cli = "claude"

# Who you are and what you care about. Every AI run reads this, and the morning brief is picked for it.
about = "Describe yourself here: where you live, what you work on, what you want to hear about."

# Claude Code permission rules for every run. Runs cannot ask, so anything not allowed is refused.
# Your claude.ai connectors appear as mcp__claude_ai_<Name>; `claude mcp list` shows what you have.
allowed_tools = [
    "mcp__notepad",
    "WebSearch",
    "WebFetch",
    "mcp__claude_ai_Gmail",
    "mcp__claude_ai_Google_Calendar",
    "mcp__claude_ai_Google_Drive",
]
disallowed_tools = [
    "mcp__claude_ai_Gmail__send_message",
    "mcp__claude_ai_Gmail__reply",
    "mcp__claude_ai_Gmail__forward",
    "mcp__claude_ai_Gmail__trash_message",
    "mcp__claude_ai_Gmail__trash_thread",
    "mcp__claude_ai_Google_Calendar__delete_event",
    "mcp__claude_ai_Google_Drive__trash_file",
]

# RSS and Atom feeds the morning brief picks from.
feeds = [
    "https://feeds.yle.fi/uutiset/v1/majorHeadlines/YLE_UUTISET.rss",
    "https://feeds.yle.fi/uutiset/v1/recent.rss?publisherIds=YLE_NEWS",
    "https://feeds.bbci.co.uk/news/world/rss.xml",
    "https://feeds.bbci.co.uk/news/business/rss.xml",
    "https://www.theguardian.com/world/rss",
    "https://feeds.npr.org/1004/rss.xml",
    "https://feeds.arstechnica.com/arstechnica/index",
    "https://www.theverge.com/rss/index.xml",
    "https://simonwillison.net/atom/everything/",
    "https://lwn.net/headlines/rss",
    "https://www.bleepingcomputer.com/feed/",
    "https://www.nature.com/nature.rss",
]
"#;

pub fn path() -> PathBuf {
    dirs::config_dir().expect("no config directory").join("notepad/config.toml")
}

pub fn load() -> Result<Config> {
    let path = path();
    if !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, DEFAULT)?;
    }
    let text = std::fs::read_to_string(&path)?;
    toml::from_str(&text).with_context(|| format!("reading {}", path.display()))
}

pub fn db_path() -> PathBuf {
    dirs::data_dir().expect("no data directory").join("notepad/notepad.db")
}
