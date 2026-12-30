mod browser;
mod history;
mod persist;
mod url_guard;
mod workspace;

use browser::{BrowserState, NavState};
use tauri::{AppHandle, Manager};
use workspace::{Bookmark, BrowserLibrary, BrowserSettings, WorkspaceState};

/// Open a link in the popup (used by the host app when a link is followed).
#[tauri::command]
fn browse_open(app: AppHandle, url: String) -> Result<(), String> {
    let url = url_guard::normalize(&url)?;
    browser::open(&app, url)
}

/// Toolbar address bar submit. Plain text is converted to a DuckDuckGo search.
#[tauri::command]
fn browse_navigate(app: AppHandle, url: String) -> Result<(), String> {
    let url = url_guard::normalize(&url)?;
    browser::navigate(&app, url)
}

#[tauri::command]
fn browse_back(app: AppHandle) -> Result<(), String> { browser::back(&app) }

#[tauri::command]
fn browse_forward(app: AppHandle) -> Result<(), String> { browser::forward(&app) }

#[tauri::command]
fn browse_reload(app: AppHandle) -> Result<(), String> { browser::reload(&app) }

#[tauri::command]
fn browse_stop(app: AppHandle) -> Result<(), String> { browser::stop(&app) }

#[tauri::command]
fn browse_external(app: AppHandle, url: String) -> Result<(), String> {
    browser::open_external(&app, &url)
}

#[tauri::command]
fn browse_state(app: AppHandle) -> NavState { browser::snapshot(&app) }

#[tauri::command]
fn browse_close(app: AppHandle) -> Result<(), String> { browser::close(&app) }

#[tauri::command]
fn browse_zoom(app: AppHandle, factor: f64) -> Result<(), String> {
    browser::set_zoom(&app, factor)
}

#[tauri::command]
fn browse_reader_toggle(app: AppHandle) -> Result<(), String> {
    browser::toggle_reader_mode(&app)
}

#[tauri::command]
fn browse_clear_data(app: AppHandle) -> Result<(), String> {
    browser::clear_browsing_data(&app)
}

#[tauri::command]
fn browse_library(app: AppHandle) -> BrowserLibrary {
    app.state::<WorkspaceState>().snapshot()
}

#[tauri::command]
fn browse_bookmark_add(app: AppHandle, url: String, title: String) -> Result<Bookmark, String> {
    let normalized = url_guard::normalize(&url)?;
    let title = if title.trim().is_empty() {
        normalized.host_str().unwrap_or("Saved page").to_string()
    } else {
        title
    };
    app.state::<WorkspaceState>().add_bookmark(normalized.to_string(), title)
}

#[tauri::command]
fn browse_bookmark_remove(app: AppHandle, id: String) -> Result<(), String> {
    app.state::<WorkspaceState>().remove_bookmark(&id)
}

#[tauri::command]
fn browse_history_clear(app: AppHandle) {
    app.state::<WorkspaceState>().clear_history();
    browser::clear_history(&app);
}

#[tauri::command]
fn browse_settings_update(app: AppHandle, settings: BrowserSettings) {
    app.state::<WorkspaceState>().update_settings(settings.clone());
    let _ = browser::set_tracker_guard(&app, settings.block_trackers);
    let _ = browser::set_lazy_media(&app, settings.lazy_media);
}

/// Lets the frontend write its errors into the same capped local log.
#[tauri::command]
fn browse_log(app: AppHandle, message: String) {
    persist::log(&app, &format!("frontend: {message}"));
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(BrowserState::default())
        .setup(|app| {
            app.manage(WorkspaceState::load(app.handle()));
            Ok(())
        })
        .on_window_event(|window, event| browser::on_window_event(window, event))
        .invoke_handler(tauri::generate_handler![
            browse_open,
            browse_navigate,
            browse_back,
            browse_forward,
            browse_reload,
            browse_stop,
            browse_external,
            browse_state,
            browse_close,
            browse_zoom,
            browse_reader_toggle,
            browse_clear_data,
            browse_library,
            browse_bookmark_add,
            browse_bookmark_remove,
            browse_history_clear,
            browse_settings_update,
            browse_log,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Rama Browser");
}
