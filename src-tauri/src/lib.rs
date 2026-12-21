pub mod calendar;
pub mod commands;
pub mod db;
pub mod mail;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::list_folders,
            commands::list_envelopes,
            commands::check_purelymail_credentials,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GnáMail");
}
