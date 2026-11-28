//! Tauri shell for SupercellD. Embeds the supercelld axum server
//! in-process so the desktop app and any external MCP agent client can
//! talk to the same cells on 127.0.0.1:8787.

use tauri::Manager;

/// CLEF / server defaults; overridable via env for development.
const DEFAULT_CLEF_URL: &str = "http://127.0.0.1:1234";
const DEFAULT_CLEF_MODEL: &str = "cloudflare_clef-flash";
const DEFAULT_PORT: u16 = 8787;

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("no app data dir")
                .join("cells");

            let clef_url = std::env::var("SUPERCELLD_CLEF_URL")
                .unwrap_or_else(|_| DEFAULT_CLEF_URL.to_string());
            let clef_model = std::env::var("SUPERCELLD_CLEF_MODEL")
                .unwrap_or_else(|_| DEFAULT_CLEF_MODEL.to_string());
            let port: u16 = std::env::var("SUPERCELLD_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(DEFAULT_PORT);

            // Run the embedded server on the shared tokio runtime.
            tauri::async_runtime::spawn(async move {
                if let Err(e) = supercelld::serve(data_dir, clef_url, clef_model, port).await {
                    eprintln!("supercelld server stopped: {e}");
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
