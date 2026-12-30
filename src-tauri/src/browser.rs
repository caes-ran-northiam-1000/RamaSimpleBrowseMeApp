//! The popup: one window containing a toolbar webview (top) and a content webview (below).
//! The content webview loads external pages and has no Tauri permissions.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Webview, WebviewBuilder,
    WebviewUrl, WebviewWindow, Window, WindowBuilder,
};
use tauri_plugin_opener::OpenerExt;
use url::Url;

use crate::history::History;
use crate::persist::{self, Geometry};
use crate::url_guard;
use crate::workspace::{self, WorkspaceState};

pub const POPUP_LABEL: &str = "rama-popup";
pub const TOOLBAR_LABEL: &str = "rama-toolbar";
pub const CONTENT_LABEL: &str = "rama-content";
pub const TOOLBAR_HEIGHT: f64 = 100.0;
pub const STATE_EVENT: &str = "rama://state";
pub const CLOSED_EVENT: &str = "rama://closed";
pub const SLOW_AFTER_SECS: u64 = 15;
const MIN_W: f64 = 480.0;
const MIN_H: f64 = 320.0;

#[derive(Default)]
pub struct BrowserState {
    pub history: Mutex<History>,
    pub loading: Mutex<bool>,
    pub slow: Mutex<bool>,
    /// Incremented on every load start, so a stale "slow" timer does nothing.
    pub load_id: Mutex<u64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NavState {
    pub url: Option<String>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub loading: bool,
    pub slow: bool,
    pub open: bool,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn snapshot(app: &AppHandle) -> NavState {
    let state = app.state::<BrowserState>();
    let h = state.history.lock().unwrap();
    let loading = *state.loading.lock().unwrap();
    let slow = *state.slow.lock().unwrap();
    NavState {
        url: h.current().map(String::from),
        can_go_back: h.can_go_back(),
        can_go_forward: h.can_go_forward(),
        loading,
        slow,
        open: app.get_window(POPUP_LABEL).is_some(),
    }
}

pub fn emit_state(app: &AppHandle) {
    let _ = app.emit(STATE_EVENT, snapshot(app));
}

fn record(app: &AppHandle, url: &str) {
    app.state::<BrowserState>().history.lock().unwrap().visit(url);
    workspace::record_visit(app, url);
}

fn content(app: &AppHandle) -> Result<Webview, String> {
    app.get_webview(CONTENT_LABEL)
        .ok_or_else(|| "The browser popup is not open".to_string())
}

/// Mark a load as started and arm the "still loading" timer.
fn begin_load(app: &AppHandle) {
    let st = app.state::<BrowserState>();
    *st.loading.lock().unwrap() = true;
    *st.slow.lock().unwrap() = false;
    let id = {
        let mut g = st.load_id.lock().unwrap();
        *g += 1;
        *g
    };
    emit_state(app);

    let timer_app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(SLOW_AFTER_SECS));
        let st = timer_app.state::<BrowserState>();
        let same_load = *st.load_id.lock().unwrap() == id;
        let still_loading = *st.loading.lock().unwrap();
        if same_load && still_loading {
            *st.slow.lock().unwrap() = true;
            emit_state(&timer_app);
        }
    });
}

fn end_load(app: &AppHandle) {
    let st = app.state::<BrowserState>();
    *st.loading.lock().unwrap() = false;
    *st.slow.lock().unwrap() = false;
    emit_state(app);
}

/// Open the popup on `url`, or reuse the open popup and navigate it.
pub fn open(app: &AppHandle, url: Url) -> Result<(), String> {
    if let Some(win) = app.get_window(POPUP_LABEL) {
        win.set_focus().map_err(err)?;
        navigate(app, url)
    } else {
        create(app, url)
    }
}

/// Saved geometry (clamped to the main window's monitor) or 80% of the main window, centered.
fn initial_geometry(app: &AppHandle, main: &WebviewWindow) -> Result<Geometry, String> {
    let scale = main.scale_factor().map_err(err)?;
    let origin = main.outer_position().map_err(err)?.to_logical::<f64>(scale);
    let base = main.inner_size().map_err(err)?.to_logical::<f64>(scale);

    let (mx, my, mw, mh) = match main.current_monitor().ok().flatten() {
        Some(m) => {
            let ms = m.scale_factor();
            let p = m.position().to_logical::<f64>(ms);
            let s = m.size().to_logical::<f64>(ms);
            (p.x, p.y, s.width, s.height)
        }
        None => (origin.x, origin.y, base.width, base.height),
    };

    if let Some(saved) = persist::load_geometry(app) {
        return Ok(persist::clamp(saved, mx, my, mw, mh, MIN_W, MIN_H));
    }

    let width = (base.width * 0.8).round();
    let height = (base.height * 0.8).round();
    Ok(Geometry {
        x: origin.x + (base.width - width) / 2.0,
        y: origin.y + (base.height - height) / 2.0,
        width,
        height,
    })
}

fn create(app: &AppHandle, url: Url) -> Result<(), String> {
    let main = app.get_webview_window("main").ok_or("Main window not found")?;
    let g = initial_geometry(app, &main)?;

    let window = WindowBuilder::new(app, POPUP_LABEL)
        .title("Rama Browser")
        .inner_size(g.width, g.height)
        .position(g.x, g.y)
        .min_inner_size(MIN_W, MIN_H)
        .build()
        .map_err(err)?;

    // Toolbar: local page, sits at the top.
    window
        .add_child(
            WebviewBuilder::new(TOOLBAR_LABEL, WebviewUrl::App("toolbar.html".into())),
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(g.width, TOOLBAR_HEIGHT),
        )
        .map_err(err)?;

    // Content: external page, fills the rest.
    let nav_app = app.clone();
    let load_app = app.clone();
    let new_app = app.clone();
    let settings = app.state::<WorkspaceState>().settings();
    let mut page_init = String::new();
    page_init.push_str(&format!(
        "window.__ramaBlockTrackers = {}; window.__ramaLazyMediaEnabled = {};",
        settings.block_trackers, settings.lazy_media
    ));
    page_init.push_str(url_guard::request_guard_script());
    page_init.push_str(url_guard::lazy_media_script());
    let content = WebviewBuilder::new(CONTENT_LABEL, WebviewUrl::External(url.clone()))
        .initialization_script(page_init)
        .on_navigation(move |next: &Url| handle_navigation(&nav_app, next))
        .on_page_load(move |_webview, payload| match payload.event() {
            PageLoadEvent::Started => begin_load(&load_app),
            PageLoadEvent::Finished => end_load(&load_app),
        })
        // target="_blank" and window.open: load in the popup instead of spawning a window.
        .on_new_window(move |new_url, _features| {
            let _ = navigate(&new_app, new_url);
            NewWindowResponse::Deny
        });

    window
        .add_child(
            content,
            LogicalPosition::new(0.0, TOOLBAR_HEIGHT),
            LogicalSize::new(g.width, (g.height - TOOLBAR_HEIGHT).max(0.0)),
        )
        .map_err(err)?;

    record(app, url.as_str());
    emit_state(app);
    Ok(())
}

/// Scheme and blocklist policy for every navigation inside the content webview.
fn handle_navigation(app: &AppHandle, next: &Url) -> bool {
    match next.scheme() {
        "http" | "https" => {
            let block_trackers = app.try_state::<WorkspaceState>()
                .map(|state| state.settings().block_trackers)
                .unwrap_or(true);
            if block_trackers && url_guard::is_blocked(next) {
                persist::log(app, &format!("blocked host: {}", next.host_str().unwrap_or("?")));
                return false;
            }
            record(app, next.as_str());
            begin_load(app);
            true
        }
        "about" => true,
        // Hand mail and phone links to the OS instead of the popup.
        "mailto" | "tel" => {
            let _ = app.opener().open_url(next.as_str(), None::<String>);
            false
        }
        _ => false,
    }
}

pub fn navigate(app: &AppHandle, url: Url) -> Result<(), String> {
    let view = content(app)?;
    record(app, url.as_str());
    view.navigate(url).map_err(err)?;
    emit_state(app);
    Ok(())
}

pub fn back(app: &AppHandle) -> Result<(), String> {
    let target = app
        .state::<BrowserState>()
        .history
        .lock()
        .unwrap()
        .back()
        .map(str::to_owned);
    go(app, target)
}

pub fn forward(app: &AppHandle) -> Result<(), String> {
    let target = app
        .state::<BrowserState>()
        .history
        .lock()
        .unwrap()
        .forward()
        .map(str::to_owned);
    go(app, target)
}

/// Clear session back/forward entries while keeping the currently displayed URL.
pub fn clear_history(app: &AppHandle) {
    app.state::<BrowserState>().history.lock().unwrap().clear_except_current();
    emit_state(app);
}

fn go(app: &AppHandle, target: Option<String>) -> Result<(), String> {
    if let Some(u) = target {
        // The echoed navigation calls record(), which is a no-op for the current entry.
        let url = Url::parse(&u).map_err(err)?;
        content(app)?.navigate(url).map_err(err)?;
        emit_state(app);
    }
    Ok(())
}

pub fn reload(app: &AppHandle) -> Result<(), String> {
    content(app)?.reload().map_err(err)
}

/// Set native webview zoom. The UI passes a multiplier, clamped to a safe range here.
pub fn set_zoom(app: &AppHandle, factor: f64) -> Result<(), String> {
    let factor = factor.clamp(0.5, 2.0);
    content(app)?.set_zoom(factor).map_err(err)
}

/// Update the script-side request guard immediately when the user changes the preference.
pub fn set_tracker_guard(app: &AppHandle, enabled: bool) -> Result<(), String> {
    if let Some(view) = app.get_webview(CONTENT_LABEL) {
        view.eval(&format!("window.__ramaBlockTrackers = {};", enabled)).map_err(err)?;
    }
    Ok(())
}

/// Toggle lazy hints on the current document; the setting is also injected at every later load.
pub fn set_lazy_media(app: &AppHandle, enabled: bool) -> Result<(), String> {
    if let Some(view) = app.get_webview(CONTENT_LABEL) {
        let script = format!(
            "window.__ramaLazyMediaEnabled = {}; if (window.__ramaLazyMediaEnabled) window.__ramaApplyLazyMedia?.();",
            enabled
        );
        view.eval(&script).map_err(err)?;
    }
    Ok(())
}

/// Clear the engine-managed site data, HTTP cache, and service workers.
pub fn clear_browsing_data(app: &AppHandle) -> Result<(), String> {
    content(app)?.clear_all_browsing_data().map_err(err)?;
    persist::log(app, "browser data clear requested (cookies, storage, cache, service workers)");
    Ok(())
}

/// Toggle a reversible, page-local reading stylesheet. No page content is sent to the app.
pub fn toggle_reader_mode(app: &AppHandle) -> Result<(), String> {
    const SCRIPT: &str = r#"(() => {
      const id = '__rama_reader_stylesheet';
      const old = document.getElementById(id);
      if (old) { old.remove(); document.documentElement.classList.remove('rama-reader-mode'); return; }
      const style = document.createElement('style');
      style.id = id;
      style.textContent = `
        html.rama-reader-mode, html.rama-reader-mode body { background:#f5f1e8 !important; color:#26231f !important; }
        html.rama-reader-mode body { max-width:100% !important; margin:0 auto !important; padding:28px 24px !important; }
        html.rama-reader-mode body > :not(main):not(article):not([role="main"]):not(#rama_reader_content) { display:none !important; }
        html.rama-reader-mode main, html.rama-reader-mode article, html.rama-reader-mode [role="main"] {
          display:block !important; max-width:760px !important; margin:0 auto !important; padding:24px 34px !important;
          background:#fffdf8 !important; color:#26231f !important; font-family:Georgia,serif !important;
          font-size:18px !important; line-height:1.75 !important; box-shadow:0 8px 40px #352b1b12 !important;
        }
        html.rama-reader-mode p, html.rama-reader-mode li { line-height:1.8 !important; }
        html.rama-reader-mode img, html.rama-reader-mode video { max-width:100% !important; height:auto !important; }
        html.rama-reader-mode a { color:#315f9b !important; }
      `;
      document.documentElement.appendChild(style);
      document.documentElement.classList.add('rama-reader-mode');
    })();"#;
    content(app)?.eval(SCRIPT).map_err(err)
}

/// Stop the current load and clear the loading state.
pub fn stop(app: &AppHandle) -> Result<(), String> {
    content(app)?.eval("window.stop()").map_err(err)?;
    end_load(app);
    Ok(())
}

pub fn open_external(app: &AppHandle, url: &str) -> Result<(), String> {
    let url = url_guard::normalize(url)?;
    app.opener().open_url(url.as_str(), None::<String>).map_err(err)
}

pub fn close(app: &AppHandle) -> Result<(), String> {
    match app.get_window(POPUP_LABEL) {
        Some(w) => w.close().map_err(err),
        None => Ok(()),
    }
}

/// Keep both child webviews sized to the popup window.
fn relayout(app: &AppHandle) {
    let Some(win) = app.get_window(POPUP_LABEL) else { return };
    let Ok(size) = win.inner_size() else { return };
    let scale = win.scale_factor().unwrap_or(1.0);
    let s = size.to_logical::<f64>(scale);

    if let Some(tb) = app.get_webview(TOOLBAR_LABEL) {
        let _ = tb.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = tb.set_size(LogicalSize::new(s.width, TOOLBAR_HEIGHT));
    }
    if let Some(c) = app.get_webview(CONTENT_LABEL) {
        let _ = c.set_position(LogicalPosition::new(0.0, TOOLBAR_HEIGHT));
        let _ = c.set_size(LogicalSize::new(s.width, (s.height - TOOLBAR_HEIGHT).max(0.0)));
    }
}

/// Remember where the popup is and how big it is, for the next open.
fn save_geometry_of(window: &Window) {
    let Ok(scale) = window.scale_factor() else { return };
    let (Ok(p), Ok(s)) = (window.outer_position(), window.inner_size()) else { return };
    let p = p.to_logical::<f64>(scale);
    let s = s.to_logical::<f64>(scale);
    // Minimized windows report huge negative positions; don't save those.
    if p.x < -10_000.0 || p.y < -10_000.0 {
        return;
    }
    persist::save_geometry(
        window.app_handle(),
        Geometry { x: p.x, y: p.y, width: s.width, height: s.height },
    );
}

/// Called for every window event; only the popup matters here.
pub fn on_window_event(window: &Window, event: &tauri::WindowEvent) {
    if window.label() != POPUP_LABEL {
        return;
    }
    let app = window.app_handle();
    match event {
        tauri::WindowEvent::Resized(_) => {
            relayout(app);
            save_geometry_of(window);
        }
        tauri::WindowEvent::Moved(_) => save_geometry_of(window),
        tauri::WindowEvent::Destroyed => {
            app.state::<BrowserState>().history.lock().unwrap().clear();
            end_load(app);
            let _ = app.emit(CLOSED_EVENT, ());
        }
        _ => {}
    }
}
