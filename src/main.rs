mod agent;
mod config;
mod jobs;
mod store;

use store::Store;

fn main() -> anyhow::Result<()> {
    let cfg = config::load()?;
    let store = Store::open(&config::db_path())?;
    match std::env::args().nth(1).as_deref() {
        Some("mcp") => todo!("{cfg:?}"),
        Some("import-keep") => todo!(),
        _ => todo!("{:?}", store.areas()),
    }
}
