use tauri::{Emitter, Manager};

pub mod audio_processor;
pub mod local_server;
pub mod lyrics;
pub mod reporting;
pub mod setup;
pub mod telemetry;
pub mod utils;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(context: tauri::Context) {
    let _ = dotenvy::dotenv();
    let mut builder = tauri::Builder::default();

    // Single-instance + deep-link integration:
    // Prevents a new window from being opened when riptune:// is triggered
    // while the app is already running. Instead, it focuses the main window
    // and emits the deep-link URL to the frontend.
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // Focus the existing window
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
                let _ = window.unminimize();
                let _ = window.show();
            }
            // Emit deep link event if a riptune:// URL was passed as argv
            for arg in &argv {
                if arg.starts_with("riptune://") {
                    let _ = app.emit("deep-link-received", arg.clone());
                    break;
                }
            }
        }));
    }

    let log_level = match std::env::var("RUST_LOG")
        .or_else(|_| std::env::var("LOG_LEVEL"))
        .unwrap_or_default()
        .to_lowercase()
        .as_str()
    {
        "trace" => log::LevelFilter::Trace,
        "debug" => log::LevelFilter::Debug,
        "info" => log::LevelFilter::Info,
        "warn" | "warning" => log::LevelFilter::Warn,
        "error" => log::LevelFilter::Error,
        "off" => log::LevelFilter::Off,
        _ => log::LevelFilter::Info,
    };

    builder
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_log::Builder::new().level(log_level).build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_deep_link::init())
        .manage(audio_processor::ProcessState(std::sync::Mutex::new(
            std::collections::HashMap::new(),
        )))
        .manage(local_server::AnalysisResults(std::sync::Mutex::new(
            std::collections::HashMap::new(),
        )))
        .setup(|app| {
            local_server::init(app.handle().clone());
            setup::init(app)
        })
        .invoke_handler(tauri::generate_handler![
            reporting::send_bug_report,
            telemetry::track_event,
            utils::read_image_base64,
            audio_processor::download_audio,
            audio_processor::check_url_info,
            audio_processor::cancel_download,
            audio_processor::check_yt_dlp_update,
            audio_processor::install_yt_dlp_update,
            audio_processor::open_file,
            audio_processor::open_folder,
            audio_processor::delete_file,
            audio_processor::update_metadata,
            audio_processor::get_default_download_dir,
            audio_processor::copy_file_to_clipboard,
            local_server::report_analysis_result,
            lyrics::get_default_lyrics_dir,
            lyrics::save_lyrics,
            lyrics::read_lyrics,
            lyrics::list_lyrics_files,
            lyrics::rename_lyrics,
            lyrics::delete_lyrics,
            lyrics::resolve_lyrics_filename
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                // Kill all active downloads/child processes
                if let Some(state) = app_handle.try_state::<audio_processor::ProcessState>() {
                    if let Ok(mut lock) = state.0.lock() {
                        for (_, mut child) in lock.drain() {
                            let _ = child.kill();
                        }
                    }
                }

                // Clean up the temporary analysis directory
                let temp_dir = std::env::temp_dir().join("riptune_analysis");
                let _ = std::fs::remove_dir_all(&temp_dir);
            }
        });
}
