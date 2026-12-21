use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Local, Utc};
use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::{ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::jobs;
use crate::store::{NewItem, Patch, Store, View};

const INSTRUCTIONS: &str = "The user's personal notebook: a journal the user writes in, and the tasks, \
notes and events sorted out of it, grouped by area, plus morning briefs. An item's `entry` is the user's own \
words, which never change, and `source` is the entry it was split from. Times are local; due is YYYY-MM-DD or YYYY-MM-DDTHH:MM. Nothing can be \
deleted: mark tasks done instead.";

type Reply = Result<String, String>;

pub async fn serve(store: Store, feeds: Vec<String>) -> anyhow::Result<()> {
    let notebook = Notebook { store: Mutex::new(store), feeds, tool_router: Notebook::tool_router() };
    notebook.serve(rmcp::transport::stdio()).await?.waiting().await?;
    Ok(())
}

struct Notebook {
    store: Mutex<Store>,
    feeds: Vec<String>,
    tool_router: ToolRouter<Self>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum ViewName {
    Inbox,
    Journal,
    Today,
    Upcoming,
    Tasks,
    Notes,
    Brief,
}

/// Pass a view, or an area to list that area's open items.
#[derive(Deserialize, JsonSchema)]
struct ListItems {
    view: Option<ViewName>,
    area: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
struct Search {
    query: String,
}

#[derive(Deserialize, JsonSchema)]
struct UpdateItem {
    id: i64,
    #[serde(flatten)]
    patch: Patch,
}

#[derive(Deserialize, JsonSchema)]
struct AddJob {
    name: String,
    /// Five-field cron in local time, e.g. "30 6 * * *".
    schedule: String,
    /// What the AI is asked to do on each run.
    prompt: String,
}

#[derive(Deserialize, JsonSchema)]
struct Id {
    id: i64,
}

#[tool_router]
impl Notebook {
    #[tool(description = "List items. Views: inbox (journal entries not sorted yet), journal (the \
        latest 200 entries, newest first, each with what was split from it), today (open tasks due today or \
        earlier, today's events), upcoming (the next 14 days), tasks (open tasks), notes, brief (newest first).")]
    fn list_items(&self, Parameters(p): Parameters<ListItems>) -> Reply {
        let view = match (p.area, p.view) {
            (Some(area), _) => View::Area(area),
            (None, Some(v)) => match v {
                ViewName::Inbox => View::Inbox,
                ViewName::Journal => return self.with(|s| s.journal(200)),
                ViewName::Today => View::Today,
                ViewName::Upcoming => View::Upcoming,
                ViewName::Tasks => View::Tasks,
                ViewName::Notes => View::Notes,
                ViewName::Brief => View::Brief,
            },
            (None, None) => View::Inbox,
        };
        self.with(|s| s.list(&view, Local::now().date_naive()))
    }

    #[tool(description = "One item by its id, with its full body.")]
    fn get_item(&self, Parameters(Id { id }): Parameters<Id>) -> Reply {
        self.with(|s| s.get(id))
    }

    #[tool(description = "Find items whose title, body or original words contain the text.")]
    fn search(&self, Parameters(p): Parameters<Search>) -> Reply {
        self.with(|s| s.search(&p.query))
    }

    #[tool(description = "The areas in use, to reuse when sorting.")]
    fn list_areas(&self) -> Reply {
        self.with(Store::areas)
    }

    #[tool(description = "Add an item. Returns its id.")]
    fn add_item(&self, Parameters(item): Parameters<NewItem>) -> Reply {
        self.with(|s| s.add(&item))
    }

    #[tool(description = "Change an item's fields. Returns the updated item.")]
    fn update_item(&self, Parameters(p): Parameters<UpdateItem>) -> Reply {
        self.with(|s| s.update(p.id, &p.patch))
    }

    #[tool(description = "Scheduled prompts the notepad app runs through the AI while it is open.")]
    fn list_jobs(&self) -> Reply {
        self.with(Store::jobs)
    }

    #[tool(description = "Schedule a prompt. Returns the job id.")]
    fn add_job(&self, Parameters(j): Parameters<AddJob>) -> Reply {
        self.with(|s| {
            jobs::next_after(&j.schedule, Local::now().naive_local())?;
            s.add_job(&j.name, &j.schedule, &j.prompt)
        })
    }

    #[tool(description = "Remove a scheduled prompt.")]
    fn remove_job(&self, Parameters(Id { id }): Parameters<Id>) -> Reply {
        self.with(|s| s.remove_job(id))
    }

    #[tool(description = "Headlines from the user's news feeds, last 24 hours, newest first.")]
    fn news_candidates(&self) -> Reply {
        Ok(serde_json::to_string(&headlines(&self.feeds)).unwrap())
    }
}

impl Notebook {
    fn with<T: Serialize>(&self, f: impl FnOnce(&Store) -> anyhow::Result<T>) -> Reply {
        let store = self.store.lock().unwrap();
        f(&store).map(|v| serde_json::to_string(&v).unwrap()).map_err(|e| format!("{e:#}"))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Notebook {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(INSTRUCTIONS)
    }
}

#[derive(Serialize)]
struct Headline {
    outlet: String,
    title: String,
    link: String,
    time: DateTime<Utc>,
    summary: String,
}

fn headlines(feeds: &[String]) -> Vec<Headline> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).build().into();
    let mut all: Vec<Headline> = std::thread::scope(|scope| {
        let fetches: Vec<_> = feeds.iter().map(|url| scope.spawn(|| fetch(&agent, url))).collect();
        fetches.into_iter().filter_map(|f| f.join().ok()?.ok()).flatten().collect()
    });
    let cutoff = Utc::now() - chrono::Duration::hours(24);
    all.retain(|h| h.time >= cutoff);
    all.sort_by_key(|h| std::cmp::Reverse(h.time));
    all.truncate(150);
    all
}

fn fetch(agent: &ureq::Agent, url: &str) -> anyhow::Result<Vec<Headline>> {
    let body = agent.get(url).call()?.body_mut().read_to_vec()?;
    let feed = feed_rs::parser::parse(&body[..])?;
    let outlet = feed.title.map_or_else(|| url.to_string(), |t| t.content);
    let entries = feed.entries.into_iter().filter_map(|e| {
        Some(Headline {
            outlet: outlet.clone(),
            title: e.title?.content,
            link: e.links.first()?.href.clone(),
            time: DateTime::from_timestamp(e.published.or(e.updated)?.timestamp().as_second(), 0)?,
            summary: e.summary.map(|s| plain(&s.content)).unwrap_or_default(),
        })
    });
    Ok(entries.collect())
}

fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => text.push(c),
            _ => {}
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect()
}
