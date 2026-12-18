mod commands;
mod db;
mod desktop;
mod error;
mod integrations;

use commands::{
    backup, calendar, focus, games, media, notes, notifications, quick_capture, spotify, system,
    tasks, turso,
};
use tauri::Manager;

pub fn run() {
    tracing_subscriber::fmt().init();
    // Registra o estado antes de criar as janelas para evitar corrida com a WebView2 na inicialização.
    let preloaded_db = db::appdata_path().map(|path| {
        tauri::async_runtime::block_on(db::Database::open_startup(
            path,
            &integrations::secrets::KeyringStore,
        ))
        .expect("Não foi possível abrir o banco local do MyHub")
    });
    let media_clients =
        integrations::MediaClients::new().expect("Não foi possível inicializar o cliente HTTP");

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(integrations::IntegrationsState::new(&media_clients))
        .manage(media_clients);

    if let Some(database) = preloaded_db {
        builder = builder.manage(database);
    }

    builder
        .setup(|app| {
            if app.try_state::<db::Database>().is_none() {
                let path = db::default_path(app.handle())?;
                let database = tauri::async_runtime::block_on(db::Database::open_startup(
                    path,
                    &integrations::secrets::KeyringStore,
                ))?;
                app.manage(database);
            }
            desktop::quick_capture::setup(app);
            desktop::scheduler::start(app.handle());
            desktop::tray::setup(app)
        })
        .on_window_event(desktop::tray::on_window_event)
        .on_window_event(desktop::quick_capture::on_window_event)
        .invoke_handler(tauri::generate_handler![
            system::health_check,
            turso::turso_status,
            turso::turso_connect,
            turso::turso_sync,
            turso::turso_disconnect,
            backup::export_backup_json,
            backup::import_backup_json,
            system::get_setting,
            system::set_setting,
            system::list_settings,
            system::search_local,
            calendar::list_calendar_events,
            calendar::create_calendar_event,
            calendar::update_calendar_event,
            calendar::delete_calendar_event,
            calendar::google_calendar_status,
            calendar::google_calendar_connect,
            calendar::google_calendar_sync,
            calendar::google_calendar_disconnect,
            spotify::spotify_status,
            spotify::spotify_connect,
            spotify::spotify_disconnect,
            spotify::spotify_now_playing,
            spotify::spotify_sync_recent,
            spotify::list_recent_tracks,
            notifications::get_notification_settings,
            notifications::update_notification_settings,
            notifications::send_test_notification,
            media::list_media,
            media::get_media_now,
            media::create_media,
            media::update_media,
            media::advance_media_progress,
            media::delete_media,
            media::search_books,
            media::search_series,
            media::sync_letterboxd,
            games::list_games,
            games::get_game_now,
            games::create_game,
            games::update_game,
            games::delete_game,
            games::games_now_playing,
            games::steam_status,
            games::steam_connect,
            games::steam_sync,
            games::steam_disconnect,
            games::xbox_status,
            games::xbox_connect,
            games::xbox_sync,
            games::xbox_disconnect,
            tasks::list_tasks,
            tasks::list_today_focus,
            tasks::create_task,
            tasks::update_task,
            tasks::delete_task,
            tasks::sweep_overdue_tasks,
            notes::list_notes,
            notes::create_note,
            notes::update_note,
            notes::delete_note,
            notes::promote_note_to_task,
            focus::start_focus_session,
            focus::finish_focus_session,
            focus::list_focus_sessions,
            quick_capture::quick_capture_submit,
            quick_capture::show_quick_capture,
            quick_capture::hide_quick_capture,
            quick_capture::toggle_quick_capture,
        ])
        .run(tauri::generate_context!())
        .expect("Não foi possível iniciar o MyHub");
}
