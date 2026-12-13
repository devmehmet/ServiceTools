// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod http;
mod runner;
mod settings;
mod traffic;

use std::collections::HashMap;
use std::sync::Mutex;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let settings_path = settings::settings_path(config_dir);
            let settings = settings::AppSettings::load(&settings_path);
            let log_dir = app.path().app_log_dir()?;
            app.manage(commands::AppState {
                project: Mutex::new(None),
                settings: Mutex::new(settings),
                settings_path,
                client: Mutex::new(None),
                inflight: Mutex::new(HashMap::new()),
                traffic: Mutex::new(traffic::TrafficLog::new(log_dir)),
                pending_refresh: Mutex::new(HashMap::new()),
                test_runs: Mutex::new(HashMap::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::remove_recent,
            commands::create_project,
            commands::open_project,
            commands::close_project,
            commands::reload_project,
            commands::export_project,
            commands::import_project_file,
            commands::import_soapui_project,
            commands::export_soapui_project,
            commands::save_project_file,
            commands::save_local,
            commands::get_workspace_state,
            commands::save_workspace_state,
            commands::add_wsdl,
            commands::refresh_prepare,
            commands::refresh_analyze,
            commands::refresh_apply,
            commands::remove_service,
            commands::update_service,
            commands::sample_request,
            commands::save_request,
            commands::new_request,
            commands::clone_request,
            commands::rename_request,
            commands::delete_request,
            commands::pretty_xml,
            commands::read_file_base64,
            commands::write_file_base64,
            commands::effective_endpoint,
            commands::send_request,
            commands::cancel_request,
            commands::get_traffic_log,
            commands::clear_traffic_log,
            commands::log_file_path,
            commands::preview_request,
            commands::resolve_variables,
            commands::request_snippet,
            commands::log_entry_snippet,
            commands::create_suite,
            commands::save_suite,
            commands::rename_suite,
            commands::delete_suite,
            commands::response_paths,
            runner::run_tests,
            runner::cancel_tests,
            runner::evaluate_assertion,
            commands::test_extractors,
            commands::clear_session_vars,
            commands::session_vars,
            commands::clear_session_value,
            commands::persist_session_value,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ServiceTools");
}
