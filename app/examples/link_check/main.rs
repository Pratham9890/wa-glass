//! Proves that the glass kit and the WhatsApp library fit into one program.
//! Opens both databases in a temporary folder. It never connects to WhatsApp.
use glass_kit::db::Db;
use whatsapp_rust::prelude::*;

/// Compiled and linked, but never called: this is the part that would go online.
async fn never_called(file: String) -> Result<(), Box<dyn std::error::Error>> {
    let bot = Bot::builder().with_backend(SqliteStore::open(&file).await?).on_qr_code(|_, _| async {}).build().await?;
    bot.run().await;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::temp_dir().join(format!("wa-glass-link-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let ours = Db::open(&folder.join("ours.db"), 1, "CREATE TABLE t (n INTEGER)", &[])?;
    let version: String = ours.ask(|c| c.query_row("SELECT sqlite_version()", [], |r| r.get(0)))?;
    let _session = SqliteStore::open(folder.join("session.db").to_str().ok_or("path")?).await?;
    std::hint::black_box(never_called as fn(String) -> _);
    println!("both databases open, SQLite {version}");
    Ok(())
}