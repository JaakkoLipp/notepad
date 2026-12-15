mod agent;
mod config;
mod jobs;
mod mcp;
mod store;
mod ui;

use store::Store;

fn main() -> anyhow::Result<()> {
    let cfg = config::load()?;
    let store = Store::open(&config::db_path())?;
    match std::env::args().nth(1).as_deref() {
        Some("mcp") => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(mcp::serve(store, cfg.feeds)),
        Some("import-keep") => todo!(),
        _ => {
            ui::run(cfg, store);
            Ok(())
        }
    }
}
