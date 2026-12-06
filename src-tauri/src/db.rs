use anyhow::Result;
use sea_orm::{ConnectOptions, Database, DatabaseConnection};
use tauri::Manager;

pub struct DbState(pub DatabaseConnection);

pub async fn open(app: &tauri::App) -> Result<DatabaseConnection> {
    let db_path = app
        .path()
        .resource_dir()
        .expect("resource dir not found")
        .join("opensdx.sqlite");

    let url = format!("sqlite://{}?mode=ro", db_path.display());
    let mut opt = ConnectOptions::new(url);
    // SeaORM/sqlx logs every query at INFO by default, which floods the
    // console given how many small reads this app does. Disable it.
    opt.sqlx_logging(false);
    let conn = Database::connect(opt).await?;
    Ok(conn)
}
