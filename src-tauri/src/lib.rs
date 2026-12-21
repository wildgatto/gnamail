pub mod ai;
pub mod calendar;
pub mod commands;
pub mod contacts;
pub mod db;
pub mod mail;

use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;

use crate::commands::DbState;
use crate::db::schema::init_db;
use crate::mail::sync_worker::{self, spawn_sync_worker};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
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
            spawn_sync_worker(app.handle().clone(), Arc::clone(&db_arc));

            // System tray / macOS menu bar icon
            let show_i = MenuItem::with_id(app, "show", "Show / Hide GnáMail", true, None::<&str>)?;
            let sync_i = MenuItem::with_id(app, "sync", "Sync Now", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &sync_i, &quit_i])?;

            let tray_handle = app.handle().clone();
            let tray_db = Arc::clone(&db_arc);
            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("GnáMail")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            if window.is_visible().unwrap_or(false) {
                                let _ = window.hide();
                            } else {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                    }
                    "sync" => {
                        let handle = tray_handle.clone();
                        let db = Arc::clone(&tray_db);
                        tauri::async_runtime::spawn(async move {
                            let _ = sync_worker::sync_once(&handle, &db).await;
                            let _ = sync_worker::sync_gmail_once(&handle, &db).await;
                        });
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            if window.is_visible().unwrap_or(false) {
                                let _ = window.hide();
                            } else {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_accounts,
            commands::add_imap_account,
            commands::remove_account,
            commands::update_account_settings,
            commands::check_gmail_credentials,
            commands::has_gmail_oauth_config,
            commands::save_gmail_oauth_config,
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
            commands::empty_trash,
            commands::send_message,
            commands::open_external_link,
            commands::download_attachment,
            commands::load_older_messages,
            commands::list_calendar_events,
            commands::sync_calendars,
            commands::create_calendar_event,
            commands::delete_calendar_event,
            commands::list_contacts,
            commands::save_contact,
            commands::delete_contact,
            commands::get_thread_messages,
            commands::list_drafts,
            commands::save_draft,
            commands::delete_draft,
            commands::move_message_to_folder,
            commands::create_folder,
            commands::rename_folder,
            commands::delete_folder,
            commands::list_mail_rules,
            commands::save_mail_rule,
            commands::delete_mail_rule,
            commands::snooze_message,
            commands::schedule_send,
            commands::list_scheduled_sends,
            commands::cancel_scheduled_send,
            commands::get_account_carddav_url,
            commands::set_account_carddav_url,
            commands::sync_contacts,
            commands::save_ai_api_key,
            commands::test_ai_connection,
            commands::ai_summarize_message,
            commands::ai_draft_reply,
            commands::check_pgp_available,
            commands::verify_pgp_message,
            commands::decrypt_pgp_message,
            commands::add_jmap_account,
            commands::add_ms_graph_account,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GnáMail");
}
