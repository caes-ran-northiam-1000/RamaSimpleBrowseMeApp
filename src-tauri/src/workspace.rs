//! Persistent browser workspace data (bookmarks, bounded history, and preferences).
//! This is deliberately JSON-backed: the data volume is small and the format is portable.

use std::{fs, path::PathBuf, sync::Mutex, time::{SystemTime, UNIX_EPOCH}};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const WORKSPACE_FILE: &str = "workspace.json";
const MAX_HISTORY: usize = 300;
const MAX_BOOKMARKS: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    pub created_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub url: String,
    pub visited_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrowserSettings {
    /// Blocks known tracker hosts on top-level navigation and by the optional page guard.
    pub block_trackers: bool,
    /// Adds conservative loading="lazy" hints to below-the-fold images and iframes.
    pub lazy_media: bool,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self { block_trackers: true, lazy_media: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BrowserLibrary {
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<HistoryEntry>,
    #[serde(default)]
    pub settings: BrowserSettings,
}

pub struct WorkspaceState {
    data: Mutex<BrowserLibrary>,
    path: Option<PathBuf>,
}

fn now_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl WorkspaceState {
    pub fn load(app: &AppHandle) -> Self {
        let path = app.path().app_data_dir().ok().map(|dir| {
            let _ = fs::create_dir_all(&dir);
            dir.join(WORKSPACE_FILE)
        });
        let data = path.as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<BrowserLibrary>(&s).ok())
            .unwrap_or_default();
        Self { data: Mutex::new(data), path }
    }

    fn save(&self, data: &BrowserLibrary) {
        let Some(path) = &self.path else { return };
        let Ok(serialized) = serde_json::to_vec_pretty(data) else { return };
        let temp = path.with_extension("json.tmp");
        if fs::write(&temp, serialized).is_ok() && fs::rename(&temp, path).is_err() {
            // Windows does not replace an existing destination with rename().
            let _ = fs::remove_file(path);
            let _ = fs::rename(temp, path);
        }
    }

    pub fn snapshot(&self) -> BrowserLibrary {
        self.data.lock().map(|data| data.clone()).unwrap_or_default()
    }

    pub fn settings(&self) -> BrowserSettings {
        self.data.lock().map(|data| data.settings.clone()).unwrap_or_default()
    }

    pub fn update_settings(&self, settings: BrowserSettings) {
        if let Ok(mut data) = self.data.lock() {
            data.settings = settings;
            self.save(&data);
        }
    }

    pub fn record_visit(&self, url: &str) {
        if let Ok(mut data) = self.data.lock() {
            if data.history.first().map(|entry| entry.url.as_str()) == Some(url) {
                if let Some(first) = data.history.first_mut() { first.visited_at = now_seconds(); }
            } else {
                data.history.insert(0, HistoryEntry { url: url.to_owned(), visited_at: now_seconds() });
            }
            data.history.truncate(MAX_HISTORY);
            self.save(&data);
        }
    }

    pub fn add_bookmark(&self, url: String, title: String) -> Result<Bookmark, String> {
        let mut data = self.data.lock().map_err(|_| "Workspace storage is unavailable".to_string())?;
        if let Some(existing) = data.bookmarks.iter().find(|b| b.url == url) {
            return Ok(existing.clone());
        }
        if data.bookmarks.len() >= MAX_BOOKMARKS {
            return Err(format!("Bookmark limit reached ({MAX_BOOKMARKS})"));
        }
        let created_at = now_seconds();
        let id = format!("{:x}-{:x}", created_at, SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        let bookmark = Bookmark {
            id,
            title: title.trim().chars().take(120).collect(),
            url,
            created_at,
        };
        data.bookmarks.insert(0, bookmark.clone());
        self.save(&data);
        Ok(bookmark)
    }

    pub fn remove_bookmark(&self, id: &str) -> Result<(), String> {
        let mut data = self.data.lock().map_err(|_| "Workspace storage is unavailable".to_string())?;
        data.bookmarks.retain(|bookmark| bookmark.id != id);
        self.save(&data);
        Ok(())
    }

    pub fn clear_history(&self) {
        if let Ok(mut data) = self.data.lock() {
            data.history.clear();
            self.save(&data);
        }
    }
}

pub fn record_visit(app: &AppHandle, url: &str) {
    if let Some(state) = app.try_state::<WorkspaceState>() { state.record_visit(url); }
}
