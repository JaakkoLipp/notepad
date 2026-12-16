mod agent;
mod config;
mod export;
mod jobs;
mod keep;
mod markdown;
mod mcp;
mod store;
mod ui;

use std::path::Path;

use anyhow::Context;
use store::Store;

fn main() -> anyhow::Result<()> {
    let cfg = config::load()?;
    let store = Store::open(&config::db_path())?;
    match std::env::args().nth(1).as_deref() {
        Some("mcp") => {
            tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(mcp::serve(store, cfg.feeds))
        }
        Some("export") => {
            let dir = std::env::args().nth(2).context("usage: notepad export <folder>")?;
            println!("Exported {} notes to {dir}.", export::export(&store, Path::new(&dir))?);
            Ok(())
        }
        Some("import-keep") => {
            let dir = std::env::args().nth(2).context("usage: notepad import-keep <Takeout/Keep folder>")?;
            println!("Imported {} notes.", keep::import(&store, Path::new(&dir))?);
            Ok(())
        }
        _ => {
            ui::run(cfg, store);
            Ok(())
        }
    }
}
