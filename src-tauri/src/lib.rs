use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use dailypaper_agent::AgentService;
use dailypaper_collector::{
    BUNDLED_COLLECTOR_CONFIG, CollectorConfig, CollectorManager, default_source_config,
    ensure_user_config, load_config,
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
            let mut source = default_source_config(name).unwrap_or_default();
            source.enabled = *enabled;
            collector_config.sources.insert(name.clone(), source);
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
    let browser_state = handle
        .state::<Arc<dailypaper_api::BrowserRuntimeState>>()
        .inner()
        .clone();
    let browser_literature_search = Arc::new(dailypaper_api::BrowserLiteratureSearch::new(
        handle.clone(),
        Arc::clone(&browser_state),
    ));
    collector_manager.set_browser_fetcher(Arc::new(dailypaper_api::BrowserPageBridge::new(
        handle.clone(),
        Arc::clone(&shared_storage),
        browser_state,
    )));
    let event_handle = handle.clone();
    collector_manager.set_progress_listener(Arc::new(
        move |snapshot: dailypaper_collector::ProgressSnapshot| {
            let _ = event_handle.emit(dailypaper_collector::COLLECTOR_PROGRESS_EVENT, snapshot);
        },
    ));
    let pdf_service = Arc::new(PdfService::new(Arc::clone(&shared_storage), pdf_dir));
    let pdf_source_server =
        Arc::new(dailypaper_api::PdfSourceServer::start(Arc::clone(&pdf_service)).await?);
    let agent_event_handle = handle.clone();
    let agent_service = Arc::new(
        AgentService::new(shared_storage, Arc::clone(&pdf_service))
            .with_literature_search(browser_literature_search)
            .with_post_turn_listener(Arc::new(move |event| {
                let _ = agent_event_handle.emit(
                    dailypaper_agent::AGENT_FOLLOW_UP_QUESTIONS_READY_EVENT,
                    event,
                );
            })),
    );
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
    handle.manage(pdf_source_server);
    handle.manage(agent_service);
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
        let mut guard = self.tray.lock().map_err(|error| error.to_string())?;
        if enabled {
            if guard.is_some() {
                self.enabled.store(true, Ordering::SeqCst);
                return Ok(());
            }
            if !tray_host_available() {
                self.enabled.store(false, Ordering::SeqCst);
                return Err("当前系统未提供系统托盘，无法启用最小化到托盘".to_owned());
            }
            let build = || -> Result<TrayIcon, String> {
                let show = MenuItem::with_id(app, "dp-tray-show", "显示主窗口", true, None::<&str>)
                    .map_err(|error| error.to_string())?;
                let quit =
                    MenuItem::with_id(app, "dp-tray-quit", "退出 DailyPaper", true, None::<&str>)
                        .map_err(|error| error.to_string())?;
                let menu =
                    Menu::with_items(app, &[&show, &quit]).map_err(|error| error.to_string())?;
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
                builder
                    .build(app)
                    .map_err(|error| format!("无法创建系统托盘：{error}"))
            };
            match build() {
                Ok(tray) => {
                    *guard = Some(tray);
                    self.enabled.store(true, Ordering::SeqCst);
                }
                Err(error) => {
                    self.enabled.store(false, Ordering::SeqCst);
                    return Err(error);
                }
            }
        } else {
            self.enabled.store(false, Ordering::SeqCst);
            if let Some(tray) = guard.take() {
                drop(tray);
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn tray_host_available() -> bool {
    use dbus::blocking::Connection;
    use std::time::Duration;

    let bus_address = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
    if bus_address.trim().is_empty() {
        let runtime_bus = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .map(|dir| dir.join("bus"));
        if !runtime_bus.is_some_and(|path| path.exists()) {
            return false;
        }
    }
    let Ok(connection) = Connection::new_session() else {
        return false;
    };
    let proxy = connection.with_proxy(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        Duration::from_millis(500),
    );
    [
        "org.kde.StatusNotifierWatcher",
        "org.freedesktop.StatusNotifierWatcher",
    ]
    .into_iter()
    .any(|name| {
        matches!(
            proxy.method_call::<(bool,), _, _, _>("org.freedesktop.DBus", "NameHasOwner", (name,)),
            Ok((true,))
        )
    })
}

#[cfg(not(target_os = "linux"))]
fn tray_host_available() -> bool {
    true
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    } else if let Some(window) = app.get_webview_window("onboarding") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

async fn should_open_onboarding(handle: &tauri::AppHandle) -> bool {
    let storage = handle.state::<Storage>();
    let Ok(meta) = storage.onboarding_meta().await else {
        return false;
    };
    if meta.completed {
        return false;
    }
    match storage.health().await {
        Ok(health) => health.paper_count == 0,
        Err(_) => true,
    }
}

#[cfg(target_os = "linux")]
fn uses_wayland_backend() -> bool {
    match std::env::var("GDK_BACKEND") {
        Ok(value) if !value.trim().is_empty() => {
            value.split(',').any(|backend| backend.trim() == "wayland")
        }
        _ => std::env::var_os("WAYLAND_DISPLAY").is_some(),
    }
}

fn create_window(handle: &tauri::AppHandle, label: &str) -> Result<(), String> {
    // Mutable only on Linux/Wayland; allow the untouched binding on other targets.
    #[allow(unused_mut)]
    let mut config = handle
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == label)
        .cloned()
        .ok_or_else(|| format!("missing {label} window configuration"))?;
    // 无边框窗口在 Wayland/GTK 下会启用 CSD 阴影边距（每边 26px），
    // 创建时补回该尺寸，保证引导窗口的可见内容区仍为配置的 816×540。
    #[cfg(target_os = "linux")]
    if label == "onboarding" && !config.decorations && uses_wayland_backend() {
        const CSD_MARGIN_TOTAL: f64 = 52.0;
        config.width += CSD_MARGIN_TOTAL;
        config.height += CSD_MARGIN_TOTAL;
        if let Some(value) = config.min_width.as_mut() {
            *value += CSD_MARGIN_TOTAL;
        }
        if let Some(value) = config.min_height.as_mut() {
            *value += CSD_MARGIN_TOTAL;
        }
        if let Some(value) = config.max_width.as_mut() {
            *value += CSD_MARGIN_TOTAL;
        }
        if let Some(value) = config.max_height.as_mut() {
            *value += CSD_MARGIN_TOTAL;
        }
    }
    let window_handle = handle.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    handle
        .run_on_main_thread(move || {
            let result = tauri::WebviewWindowBuilder::from_config(&window_handle, &config)
                .and_then(|builder| builder.devtools(cfg!(debug_assertions)).build())
                .map(|window| {
                    let _ = window.center();
                })
                .map_err(|error| error.to_string());
            let _ = tx.send(result);
        })
        .map_err(|error| error.to_string())?;
    rx.recv_timeout(std::time::Duration::from_secs(10))
        .map_err(|_| format!("创建 {label} 窗口超时"))?
}

#[tauri::command]
async fn finish_onboarding_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.eval("window.location.reload()");
        main.show().map_err(|error| error.to_string())?;
        let _ = main.unminimize();
        let _ = main.set_focus();
    } else {
        create_window(&app, "main")?;
    }
    if let Some(onboarding) = app.get_webview_window("onboarding") {
        let _ = onboarding.close();
    }
    Ok(())
}

#[tauri::command]
async fn open_onboarding_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(onboarding) = app.get_webview_window("onboarding") {
        let _ = onboarding.show();
        let _ = onboarding.unminimize();
        let _ = onboarding.set_focus();
        return Ok(());
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }
    if let Err(error) = create_window(&app, "onboarding") {
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.show();
            let _ = main.set_focus();
        }
        return Err(error);
    }
    Ok(())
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

fn create_initial_window(handle: &tauri::AppHandle, label: &str) {
    if let Err(error) = create_window(handle, label) {
        eprintln!("failed to create DailyPaper window: {error}");
        handle.exit(1);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[allow(unknown_lints, clippy::large_unopt_stack_frames)]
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
            dailypaper_api::ga_track_events,
            dailypaper_api::get_browser_publishers,
            dailypaper_api::browser_extract_page,
            dailypaper_api::open_external_url,
            dailypaper_api::get_bootstrap,
            dailypaper_api::get_pool_page,
            dailypaper_api::get_recommendations_page,
            dailypaper_api::get_preferences,
            dailypaper_api::ensure_daily_recommendation,
            dailypaper_api::rebuild_daily_recommendation,
            dailypaper_api::export_favorites_markdown,
            dailypaper_api::get_app_config,
            dailypaper_api::save_app_config,
            dailypaper_api::get_collector_status,
            dailypaper_api::update_collector_schedule,
            dailypaper_api::trigger_collect,
            dailypaper_api::get_collector_journals,
            dailypaper_api::save_collector_journals,
            dailypaper_api::get_collector_arxiv_categories,
            dailypaper_api::save_collector_arxiv_categories,
            dailypaper_api::get_collector_biorxiv_categories,
            dailypaper_api::save_collector_biorxiv_categories,
            dailypaper_api::get_ai_features,
            dailypaper_api::save_ai_features,
            dailypaper_api::save_ai_settings,
            dailypaper_api::get_ai_providers,
            dailypaper_api::discover_ai_models,
            dailypaper_api::create_ai_provider,
            dailypaper_api::update_ai_provider,
            dailypaper_api::delete_ai_provider,
            dailypaper_api::set_default_ai_provider,
            dailypaper_api::test_ai_provider,
            dailypaper_api::translate_paper,
            dailypaper_api::interpret_paper,
            dailypaper_api::save_recommendation_profile,
            dailypaper_api::get_pdf_settings,
            dailypaper_api::save_pdf_settings,
            dailypaper_api::get_pdf_metadata,
            dailypaper_api::download_paper_pdf,
            dailypaper_api::find_favorite_pdf,
            dailypaper_api::resume_favorite_pdf_downloads,
            dailypaper_api::read_local_pdf,
            dailypaper_api::resolve_pdf_source_url,
            dailypaper_api::open_pdf_window,
            dailypaper_api::restore_pdf_window,
            dailypaper_api::list_annotations,
            dailypaper_api::start_agent_run,
            dailypaper_api::cancel_agent_run,
            dailypaper_api::submit_agent_snapshot,
            dailypaper_api::list_agent_conversations,
            dailypaper_api::get_agent_conversation,
            dailypaper_api::list_agent_conversation_user_messages,
            dailypaper_api::rename_agent_conversation,
            dailypaper_api::delete_agent_conversation,
            dailypaper_api::search_agent_conversations,
            dailypaper_api::resolve_agent_annotations,
            dailypaper_api::generate_agent_follow_up_questions,
            dailypaper_api::get_agent_context_status,
            dailypaper_api::compact_agent_conversation,
            dailypaper_api::search_agent_memories,
            dailypaper_api::list_agent_memories,
            dailypaper_api::delete_agent_memory,
            dailypaper_api::reset_agent_memories,
            dailypaper_api::save_agent_artifact,
            dailypaper_api::library_get_page,
            dailypaper_api::library_create_collection,
            dailypaper_api::library_rename_collection,
            dailypaper_api::library_set_collection_icon,
            dailypaper_api::library_delete_collection,
            dailypaper_api::library_set_paper_collections,
            dailypaper_api::library_set_paper_tags,
            dailypaper_api::library_delete_tag,
            dailypaper_api::library_rename_tag,
            dailypaper_api::library_delete_paper,
            dailypaper_api::library_restore_paper,
            dailypaper_api::library_get_trash,
            dailypaper_api::library_purge_paper,
            dailypaper_api::library_refresh_metadata,
            dailypaper_api::library_import_pdf,
            dailypaper_api::library_add_by_doi,
            dailypaper_api::library_send_paper,
            dailypaper_api::library_pdf_sources,
            dailypaper_api::library_download_pdf,
            dailypaper_api::library_read_attachment,
            dailypaper_api::library_attachment_metadata,
            dailypaper_api::library_delete_attachment,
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
            dailypaper_api::archive_feedback,
            dailypaper_api::restore_feedback_archive,
            dailypaper_api::delete_feedback_archive,
            dailypaper_api::set_favorite,
            dailypaper_api::save_favorite_note,
            dailypaper_api::get_favorites_page,
            set_minimize_to_tray,
            open_onboarding_window,
            finish_onboarding_window
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                let controller = window.state::<TrayController>();
                if controller.enabled.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                    return;
                }
            }
            if !matches!(event, tauri::WindowEvent::Destroyed) {
                return;
            }
            if window.label() == "onboarding" {
                let app = window.app_handle();
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.show();
                    let _ = main.unminimize();
                    let _ = main.set_focus();
                } else {
                    app.exit(0);
                }
            }
        })
        .setup(|app| {
            app.manage(TrayController::default());
            app.manage(dailypaper_api::GaRuntimeState::from_env());
            app.manage(Arc::new(dailypaper_api::BrowserRuntimeState::from_env()));
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                match initialize_backend(&handle).await {
                    Ok(()) => {
                        let label = if should_open_onboarding(&handle).await {
                            "onboarding"
                        } else {
                            "main"
                        };
                        create_initial_window(&handle, label);
                    }
                    Err(error) => {
                        eprintln!("DailyPaper backend initialization failed: {error}");
                        create_initial_window(&handle, "main");
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
