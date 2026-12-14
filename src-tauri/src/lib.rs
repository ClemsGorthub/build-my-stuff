mod auth;
mod db;
mod esi;
mod fc;

use db::DbState;
use std::sync::Mutex;
use tauri::{
    AppHandle, Manager, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

fn restore_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn ping_db(state: tauri::State<'_, DbState>) -> Result<i64, String> {
    let conn = state.inner().0.lock().map_err(|e| e.to_string())?;
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM characters", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    Ok(count)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build());

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            restore_main_window(app);
        }));
    }

    builder
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // 1. Initialize EVE Indy Desk SQLite database inside Windows AppData
            let app_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_dir)?;
            let conn = db::init_db(app_dir.join("indy.db"))?;
            app.manage(DbState(Mutex::new(conn)));

            // 2. Initialize merged FC Intel & Scouting module (`fc_intel.db`, log watcher & FcState)
            fc::commands::init_fc_module(app)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

            // 3. Build system tray icon and right-click menu
            let open_i = MenuItem::with_id(app, "open", "Open EVE Indy Desk", true, None::<&str>)?;
            let sync_i = MenuItem::with_id(app, "sync", "Sync Now", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &sync_i, &quit_i])?;

            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("EVE Indy Desk")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => restore_main_window(app),
                    "sync" => {
                        println!("Manual sync triggered from tray");
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        restore_main_window(tray.app_handle());
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Only minimize the main Indy window to tray; let pop-out Intel windows close normally
                if window.label() == "main" {
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            // --- EVE Indy Desk Commands ---
            ping_db,
            auth::start_eve_login,
            auth::get_characters,
            auth::remove_character,
            esi::sync_all_characters,
            esi::get_dashboard_data,
            // --- Merged FC Intel & Scouting Commands ---
            fc::commands::set_click_through,
            fc::commands::set_overlay_size,
            fc::commands::open_intel_window,
            fc::commands::open_scouting_window,
            fc::commands::get_db_path,
            fc::commands::get_scouting_config,
            fc::commands::save_scouting_config,
            fc::commands::discover_intel_channels,
            fc::commands::get_intel_feed,
            fc::commands::simulate_intel_chat,
            fc::commands::clear_intel_feed,
            fc::commands::list_eve_regions,
            fc::commands::scan_region_targets,
            fc::commands::get_route_ahead,
            fc::commands::get_system_recon,
            fc::commands::get_ess_quadrants,
            fc::commands::get_npc_delta_status,
            fc::commands::get_region_ship_meta,
            fc::commands::run_system_deep_audit,
            fc::commands::run_alliance_deep_audit,
            fc::commands::get_alliance_recon,
            fc::commands::get_eve_scout_wormholes,
            fc::commands::get_integrations_config,
            fc::commands::save_integrations_config,
            fc::commands::get_apps_script_template,
            fc::commands::test_google_sheet_bridge,
            fc::commands::export_deep_audit_to_sheet,
            fc::commands::test_evemetro_bridge,
            fc::commands::lookup_eve_character_ids,
            fc::commands::fetch_nexum_maps,
            fc::commands::get_shortcut_summary,
            fc::commands::sync_shortcuts_now,
            fc::commands::simulate_nexum_chain,
            fc::commands::clear_simulated_shortcuts,
            fc::commands::list_recorded_hubs,
            fc::commands::save_recorded_hub,
            fc::commands::delete_recorded_hub,
            fc::commands::sync_hubs_from_sheet,
            fc::commands::list_scout_observations,
            fc::commands::add_scout_observation,
            fc::commands::delete_scout_observation,
            fc::commands::get_region_for_system,
            fc::commands::parse_eft_fit,
            fc::commands::list_doctrines,
            fc::commands::create_doctrine,
            fc::commands::delete_doctrine,
            fc::commands::save_fit_to_doctrine,
            fc::commands::get_doctrine_summary,
            fc::commands::set_fit_ammo,
            fc::commands::set_doctrine_ammo,
            fc::commands::recommend_doctrine_ammo,
            fc::commands::update_doctrine_fit_count,
            fc::commands::set_doctrine_fit_variant,
            fc::commands::reset_doctrine_counts,
            fc::commands::remove_fit_from_doctrine,
            fc::commands::get_sso_status,
            fc::commands::save_eve_client_id,
            fc::commands::start_eve_sso_login,
            fc::commands::logout_eve_sso,
            fc::commands::sync_blue_standings_now,
            fc::commands::set_use_live_esi_fleet,
            fc::commands::get_log_status,
            fc::commands::set_custom_logs_dir,
            fc::commands::get_blue_tickers,
            fc::commands::set_blue_tickers,
            fc::commands::set_tactical_modes,
            fc::commands::get_tactical_snapshot,
            fc::commands::record_combat_event,
            fc::commands::clear_combat_state,
            fc::commands::ingest_clipboard_text,
            fc::commands::enrich_current_local,
            fc::commands::simulate_test_fight
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
