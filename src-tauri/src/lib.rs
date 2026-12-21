pub mod calendar;
pub mod commands;
pub mod db;
pub mod mail;

use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use tauri::Manager;

use crate::commands::DbState;
use crate::db::schema::init_db;
use crate::mail::sync_worker::spawn_sync_worker;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            std::fs::create_dir_all(&app_data_dir).expect("failed to create app data dir");
            let db_path = app_data_dir.join("gnamail.sqlite");

            let conn = Connection::open(&db_path).expect("failed to open SQLite database");
            init_db(&conn).expect("failed to initialize SQLite schema");

            let db_arc = Arc::new(Mutex::new(conn));
            app.manage(DbState(Arc::clone(&db_arc)));
            spawn_sync_worker(app.handle().clone(), db_arc);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_accounts,
            commands::add_imap_account,
            commands::remove_account,
            commands::check_gmail_credentials,
            commands::start_gmail_oauth,
            commands::list_cached_folders,
            commands::get_cached_messages,
            commands::get_unified_inbox_messages,
            commands::trigger_sync,
            commands::search_messages,
            commands::get_message_body,
            commands::mark_message_read,
            commands::toggle_message_flag,
            commands::archive_message,
            commands::delete_message,
            commands::send_message,
            commands::open_external_link,
            commands::download_attachment,
            commands::load_older_messages,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GnáMail");
}
