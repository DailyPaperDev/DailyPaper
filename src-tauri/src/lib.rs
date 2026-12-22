use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use dailypaper_collector::{
    BUNDLED_COLLECTOR_CONFIG, CollectorConfig, CollectorManager, SourceConfig, ensure_user_config,
    load_config,
};
use dailypaper_core::ConfigCenter;
use dailypaper_paths::{DataDirectoryStore, PathInputs, RuntimePaths};
use dailypaper_pdf::{FullTextService, PdfService};
use dailypaper_runtime::RuntimeService;
use dailypaper_storage::Storage;
use std::path::PathBuf;
use tauri::{
    Emitter, Manager,
    menu::{Menu, MenuEvent, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};

async fn initialize_backend(handle: &tauri::AppHandle) -> Result<(), String> {
    let app_data_dir = handle
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    let log_dir = handle
        .path()
        .app_log_dir()
        .map_err(|error| error.to_string())?;
    let default_data_dir = if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../runtime")
    } else {
        app_data_dir.join("data")
    };
    let location_store = DataDirectoryStore::new(&app_data_dir);
    let mut inputs = PathInputs::from_process(default_data_dir.clone(), default_data_dir)
        .map_err(|error| error.to_string())?;
    inputs.persisted_data_dir = location_store.load().map_err(|error| error.to_string())?;
    let runtime_paths = RuntimePaths::from_inputs(&inputs).map_err(|error| error.to_string())?;
    let resolved_paths = runtime_paths.current();
    let data_dir = resolved_paths.data_dir.clone();
    let database_path = resolved_paths.database_path.clone();
    let pdf_dir = resolved_paths.pdf_dir.clone();
    let runtime = RuntimeService::initialize(env!("CARGO_PKG_VERSION"), resolved_paths, log_dir)
        .map_err(|error| error.to_string())?;
    location_store
        .save(&data_dir)
        .map_err(|error| error.to_string())?;
    let storage = Storage::open_with_data_dir(database_path, data_dir)
        .await
        .map_err(|error| error.to_string())?;
    if let Err(error) = ensure_user_config(&storage).await {
        eprintln!("failed to prepare collector config: {error}");
    }
    let app_config = dailypaper_api::load_app_config(&storage).await;
    let mut collector_config = load_config(&storage).await.unwrap_or_else(|_| {
        CollectorConfig::from_json_str(BUNDLED_COLLECTOR_CONFIG)
            .expect("bundled collector configuration should be valid")
    });
    collector_config.concurrency = app_config.collector.concurrency;
    collector_config.max_per_source = app_config.collector.max_per_source;
    for (name, enabled) in &app_config.collector.sources {
        if let Some(source) = collector_config.sources.get_mut(name) {
            source.enabled = *enabled;
        } else {
            collector_config.sources.insert(
                name.clone(),
                SourceConfig {
                    enabled: *enabled,
                    base_url: String::new(),
                },
            );
        }
    }
    dailypaper_net::refresh_proxy();
    drop(dailypaper_net::spawn_proxy_watcher(
        std::time::Duration::from_secs(2),
    ));
    let shared_storage = Arc::new(storage.clone());
    let collector_manager = Arc::new(CollectorManager::new(
        Arc::clone(&shared_storage),
        collector_config,
    ));
    let event_handle = handle.clone();
    collector_manager.set_progress_listener(Arc::new(
        move |snapshot: dailypaper_collector::ProgressSnapshot| {
            let _ = event_handle.emit(dailypaper_collector::COLLECTOR_PROGRESS_EVENT, snapshot);
        },
    ));
    let pdf_service = Arc::new(PdfService::new(shared_storage, pdf_dir));
    let fulltext_service = Arc::new(FullTextService::new(Arc::clone(&pdf_service)));
    let desktop_paths = dailypaper_api::DesktopPathState::new(
        runtime_paths,
        location_store,
        Arc::clone(&pdf_service),
        Arc::clone(&collector_manager),
    );
    handle.manage(runtime);
    handle.manage(ConfigCenter::new(app_config));
    handle.manage(storage);
    handle.manage(collector_manager.clone());
    handle.manage(pdf_service);
    handle.manage(Arc::new(dailypaper_api::FavoritePdfJobs::new()));
    handle.manage(fulltext_service);
    handle.manage(desktop_paths);
    handle.manage(dailypaper_api::DataMigrationState::default());
    handle.manage(dailypaper_api::AiOperationLocks::default());
    drop(collector_manager.spawn_scheduler());
    Ok(())
}

#[derive(Default)]
struct TrayController {
    enabled: AtomicBool,
    tray: Mutex<Option<TrayIcon>>,
}

impl TrayController {
    fn set_enabled(&self, app: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
        self.enabled.store(enabled, Ordering::SeqCst);
        let mut guard = self.tray.lock().map_err(|error| error.to_string())?;
        if enabled {
            if guard.is_some() {
                return Ok(());
            }
            let show = MenuItem::with_id(app, "dp-tray-show", "显示主窗口", true, None::<&str>)
                .map_err(|error| error.to_string())?;
            let quit =
                MenuItem::with_id(app, "dp-tray-quit", "退出 DailyPaper", true, None::<&str>)
                    .map_err(|error| error.to_string())?;
            let menu = Menu::with_items(app, &[&show, &quit]).map_err(|error| error.to_string())?;
            let mut builder = TrayIconBuilder::with_id("dailypaper-tray")
                .menu(&menu)
                .tooltip("DailyPaper")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event: MenuEvent| match event.id().as_ref() {
                    "dp-tray-show" => show_main_window(app),
                    "dp-tray-quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon().cloned() {
                builder = builder.icon(icon);
            }
            *guard = Some(builder.build(app).map_err(|error| error.to_string())?);
        } else if let Some(tray) = guard.take() {
            drop(tray);
        }
        Ok(())
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn set_minimize_to_tray(
    app: tauri::AppHandle,
    controller: tauri::State<'_, TrayController>,
    enabled: bool,
) -> Result<bool, String> {
    controller.set_enabled(&app, enabled)?;
    Ok(enabled)
}

fn create_main_window(handle: &tauri::AppHandle) -> Result<(), String> {
    let config = handle
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .ok_or_else(|| "missing main window configuration".to_owned())?;
    let window_handle = handle.clone();
    handle
        .run_on_main_thread(move || {
            let result = tauri::WebviewWindowBuilder::from_config(&window_handle, &config)
                .and_then(|builder| builder.build());
            if let Err(error) = result {
                eprintln!("failed to create DailyPaper window: {error}");
                window_handle.exit(1);
            }
        })
        .map_err(|error| error.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(tauri::generate_handler![
            dailypaper_api::get_runtime_info,
            dailypaper_api::open_external_url,
            dailypaper_api::get_bootstrap,
            dailypaper_api::get_pool_page,
            dailypaper_api::get_recommendations_page,
            dailypaper_api::get_preferences,
            dailypaper_api::ensure_daily_recommendation,
            dailypaper_api::rebuild_daily_recommendation,
            dailypaper_api::get_keywords,
            dailypaper_api::export_favorites_markdown,
            dailypaper_api::inspect_legacy_data,
            dailypaper_api::import_legacy_data,
            dailypaper_api::get_app_config,
            dailypaper_api::save_app_config,
            dailypaper_api::get_collector_status,
            dailypaper_api::get_collector_schedule,
            dailypaper_api::update_collector_schedule,
            dailypaper_api::trigger_collect,
            dailypaper_api::get_collector_journals,
            dailypaper_api::save_collector_journals,
            dailypaper_api::get_collector_history,
            dailypaper_api::get_ai_features,
            dailypaper_api::save_ai_features,
            dailypaper_api::get_ai_settings,
            dailypaper_api::save_ai_settings,
            dailypaper_api::get_ai_providers,
            dailypaper_api::create_ai_provider,
            dailypaper_api::update_ai_provider,
            dailypaper_api::delete_ai_provider,
            dailypaper_api::set_default_ai_provider,
            dailypaper_api::test_ai_provider,
            dailypaper_api::translate_paper,
            dailypaper_api::interpret_paper,
            dailypaper_api::get_recommendation_profile,
            dailypaper_api::save_recommendation_profile,
            dailypaper_api::get_pdf_settings,
            dailypaper_api::save_pdf_settings,
            dailypaper_api::download_paper_pdf,
            dailypaper_api::find_favorite_pdf,
            dailypaper_api::resume_favorite_pdf_downloads,
            dailypaper_api::read_local_pdf,
            dailypaper_api::open_pdf_window,
            dailypaper_api::restore_pdf_window,
            dailypaper_api::list_local_pdfs,
            dailypaper_api::list_annotations,
            dailypaper_api::create_annotation,
            dailypaper_api::update_annotation,
            dailypaper_api::delete_annotation,
            dailypaper_api::get_setup_status,
            dailypaper_api::change_setup_data_dir,
            dailypaper_api::complete_onboarding,
            dailypaper_api::get_local_paths,
            dailypaper_api::migrate_data_dir,
            dailypaper_api::get_path_migration_status,
            dailypaper_api::save_feedback,
            dailypaper_api::save_feedback_bulk,
            dailypaper_api::reset_feedback,
            dailypaper_api::list_feedback_archives,
            dailypaper_api::archive_feedback,
            dailypaper_api::restore_feedback_archive,
            dailypaper_api::delete_feedback_archive,
            dailypaper_api::set_favorite,
            dailypaper_api::save_favorite_note,
            dailypaper_api::get_favorites_page,
            dailypaper_api::list_favorites,
            set_minimize_to_tray
        ])
        .setup(|app| {
            app.manage(TrayController::default());
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                match initialize_backend(&handle).await {
                    Ok(()) => {
                        if let Err(error) = create_main_window(&handle) {
                            eprintln!("failed to create DailyPaper window: {error}");
                            handle.exit(1);
                        }
                    }
                    Err(error) => {
                        eprintln!("DailyPaper backend initialization failed: {error}");
                        if let Err(window_error) = create_main_window(&handle) {
                            eprintln!("failed to create DailyPaper window: {window_error}");
                            handle.exit(1);
                        }
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
