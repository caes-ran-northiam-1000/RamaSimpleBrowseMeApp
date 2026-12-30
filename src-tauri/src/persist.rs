//! Small local persistence: popup geometry and a size-capped log file.
//! Plain JSON/text in the app data directory, so there is no extra plugin to configure.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const GEOMETRY_FILE: &str = "popup-geometry.json";
const LOG_FILE: &str = "rama.log";
const MAX_LOG_BYTES: u64 = 512 * 1024;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

fn dir(app: &AppHandle) -> Option<PathBuf> {
    let d = app.path().app_data_dir().ok()?;
    fs::create_dir_all(&d).ok()?;
    Some(d)
}

pub fn load_geometry(app: &AppHandle) -> Option<Geometry> {
    let text = fs::read_to_string(dir(app)?.join(GEOMETRY_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_geometry(app: &AppHandle, g: Geometry) {
    if let (Some(d), Ok(text)) = (dir(app), serde_json::to_string(&g)) {
        let _ = fs::write(d.join(GEOMETRY_FILE), text);
    }
}

/// Append a timestamped line. Rotates to `rama.log.1` once the file exceeds the cap.
pub fn log(app: &AppHandle, message: &str) {
    let Some(d) = dir(app) else { return };
    let path = d.join(LOG_FILE);
    if fs::metadata(&path).map(|m| m.len() > MAX_LOG_BYTES).unwrap_or(false) {
        let _ = fs::rename(&path, d.join("rama.log.1"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{ts}] {message}");
    }
}

/// Keep a saved geometry fully visible on the given monitor (all values logical).
pub fn clamp(g: Geometry, mx: f64, my: f64, mw: f64, mh: f64, min_w: f64, min_h: f64) -> Geometry {
    let width = g.width.max(min_w.min(mw)).min(mw);
    let height = g.height.max(min_h.min(mh)).min(mh);
    let x = g.x.max(mx).min((mx + mw - width).max(mx));
    let y = g.y.max(my).min((my + mh - height).max(my));
    Geometry { x, y, width, height }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_moves_offscreen_window_back_in() {
        let g = Geometry { x: 5000.0, y: -300.0, width: 800.0, height: 600.0 };
        let c = clamp(g, 0.0, 0.0, 1920.0, 1080.0, 480.0, 320.0);
        assert_eq!(c.x, 1120.0);
        assert_eq!(c.y, 0.0);
        assert_eq!(c.width, 800.0);
    }

    #[test]
    fn clamp_shrinks_oversized_window() {
        let g = Geometry { x: 0.0, y: 0.0, width: 4000.0, height: 3000.0 };
        let c = clamp(g, 0.0, 0.0, 1280.0, 720.0, 480.0, 320.0);
        assert_eq!(c.width, 1280.0);
        assert_eq!(c.height, 720.0);
    }
}
