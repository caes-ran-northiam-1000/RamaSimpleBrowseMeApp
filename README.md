# RamaSimpleBrowseMeApp

A lightweight in-app link browser for Tauri 2 (Rust backend, React + TypeScript + Vite frontend).
Clicking a link opens a popup centered over the main window. The popup has back, forward,
reload/stop, an address bar, copy link, and "Open in external browser".

## Run it

Prerequisites: Rust (stable), Node 18+, and the Tauri 2 OS prerequisites
(https://v2.tauri.app/start/prerequisites/). On Linux this means WebKitGTK 4.1.

```bash
npm install
npm run tauri dev        # development
npm run build            # type-check and build the frontend
cd src-tauri && cargo test   # Rust unit tests
```

Frontend-only work: `npm run dev` opens the notes UI in a browser. Tauri calls are mocked there
and logged to the console.

## Features

- Popup at 80% of the main window, centered on first open. Size and position are remembered
  between opens and clamped back on-screen if a monitor changes.
- Toolbar: back, forward, reload (switches to stop while loading), address bar, copy link, and
  "Open in external browser".
- Slow-load indicator: after 15 seconds the status changes to "Still loading…" and Stop stays
  available.
- Shortcuts (while the toolbar has focus): Ctrl/Cmd+L focus address bar, Ctrl/Cmd+R reload,
  Alt+← back, Alt+→ forward, Esc closes the popup. In the address bar, Esc restores the URL.
- Links with `target="_blank"` or `window.open` load in the popup instead of spawning windows.
- `mailto:` and `tel:` go to the OS. Only `http`, `https`, and `about` load in the popup.
- A small host blocklist for ad and tracker domains (`BLOCKED_HOSTS` in `url_guard.rs`).
- Log file `rama.log` in the app data directory, capped at 512 KB with one rotated backup.
  Frontend errors are written there too.
- CSP on the app's own pages. The external content webview has no Tauri permissions.
- GitHub Actions workflow that runs the build and Rust tests on Linux, Windows, and macOS.

## Layout

```
src/                      React frontend
  api.ts                  Typed command wrappers, events, and browser-only mock
  Notes.tsx               Demo host app (main window) showing link-following
  Toolbar.tsx             Popup toolbar, shortcuts, and status
  main.tsx                Entry for index.html
  toolbar-main.tsx        Entry for toolbar.html
src-tauri/src/
  lib.rs                  Commands and app builder
  browser.rs              Popup window, child webviews, navigation, slow-load timer, events
  history.rs              Back/forward stack (pure, tested)
  url_guard.rs            Normalization, scheme policy, blocklist (pure, tested)
  persist.rs              Geometry persistence, clamping, rotating log (pure parts tested)
src-tauri/capabilities/   Only the main window and toolbar get Tauri APIs
.github/workflows/ci.yml  Cross-platform build and test
```

## How it works

- `browse_open(url)` creates the popup, or reuses it and navigates. This is the only call a host
  app needs.
- The popup is one window with two child webviews: the local toolbar and the external content.
- Rust owns history. Every navigation, including link clicks, is recorded through `on_navigation`.
- Rust emits `rama://state` (url, canGoBack, canGoForward, loading, slow, open) on every change,
  and `rama://closed` when the popup closes.

## Known limits

- Uses Tauri's `unstable` feature for child webviews. Pin your Tauri version.
- Keyboard shortcuts only work while the toolbar has focus. Keys typed into the page don't reach
  them. Global shortcuts would need `tauri-plugin-global-shortcut`.
- The popup is not always-on-top and is not a child of the main window.
- Single-page apps that change the URL with `pushState` don't add history entries yet.
- Redirects add extra history entries.
- Downloads are not intercepted.
- Cookies are shared with the default webview profile, so logins persist.
- The CSP allows `'unsafe-inline'` scripts because Vite's dev server needs it. Remove it from
  `script-src` in `tauri.conf.json` for production builds, which don't need it.
- Desktop only.
- Verify the `on_new_window` closure signature against your Tauri 2.x version if it fails to compile.
- Not implemented: reader mode, link preview on hover, save-to-note, offline cache, squircle shape,
  per-domain policies beyond the blocklist, plugin packaging, typed bindings from Rust to TypeScript.

## Reusing it in another app

Copy `src-tauri/src/browser.rs`, `history.rs`, `url_guard.rs`, `persist.rs`, the `browse_*`
commands from `lib.rs`, and `Toolbar.tsx` plus `api.ts`. Add `toolbar.html` and its entry as a
second Vite input. Then call `browse.open(url)` from your code.
