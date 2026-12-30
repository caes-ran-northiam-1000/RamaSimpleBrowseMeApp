import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface NavState {
  url: string | null;
  canGoBack: boolean;
  canGoForward: boolean;
  loading: boolean;
  slow: boolean;
  open: boolean;
}

export interface Bookmark {
  id: string;
  title: string;
  url: string;
  createdAt: number;
}

export interface HistoryEntry {
  url: string;
  visitedAt: number;
}

export interface BrowserSettings {
  blockTrackers: boolean;
  lazyMedia: boolean;
}

export interface BrowserLibrary {
  bookmarks: Bookmark[];
  history: HistoryEntry[];
  settings: BrowserSettings;
}

const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

let mockState: NavState = {
  url: null,
  canGoBack: false,
  canGoForward: false,
  loading: false,
  slow: false,
  open: false,
};

let mockLibrary: BrowserLibrary = {
  bookmarks: [
    { id: "demo-1", title: "Tauri documentation", url: "https://v2.tauri.app/", createdAt: 0 },
    { id: "demo-2", title: "React documentation", url: "https://react.dev/", createdAt: 0 },
  ],
  history: [],
  settings: { blockTrackers: true, lazyMedia: true },
};

/** Typed bridge to Rust, with a small in-memory fallback for browser-only UI development. */
async function call<T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return invoke<T>(cmd, args);
  console.info("[Rama mock]", cmd, args ?? "");

  if (cmd === "browse_state") return structuredClone(mockState) as T;
  if (cmd === "browse_library") return structuredClone(mockLibrary) as T;
  if (cmd === "browse_open" || cmd === "browse_navigate") {
    const url = normalizeMockInput(String(args?.url ?? ""));
    mockState = { ...mockState, url, open: true, loading: false };
    mockLibrary.history = [
      { url, visitedAt: Math.floor(Date.now() / 1000) },
      ...mockLibrary.history.filter((entry) => entry.url !== url),
    ].slice(0, 300);
    return undefined as T;
  }
  if (cmd === "browse_bookmark_add") {
    const url = normalizeMockInput(String(args?.url ?? ""));
    let bookmark = mockLibrary.bookmarks.find((item) => item.url === url);
    if (!bookmark) {
      bookmark = {
        id: `mock-${Date.now()}`,
        title: String(args?.title ?? new URL(url).hostname),
        url,
        createdAt: Math.floor(Date.now() / 1000),
      };
      mockLibrary.bookmarks = [bookmark, ...mockLibrary.bookmarks];
    }
    return bookmark as T;
  }
  if (cmd === "browse_bookmark_remove") {
    mockLibrary.bookmarks = mockLibrary.bookmarks.filter((item) => item.id !== args?.id);
  }
  if (cmd === "browse_history_clear") {
    mockLibrary.history = [];
    mockState = { ...mockState, canGoBack: false, canGoForward: false };
  }
  if (cmd === "browse_settings_update") mockLibrary.settings = args?.settings as BrowserSettings;
  if (cmd === "browse_close") mockState = { ...mockState, open: false };
  return undefined as T;
}

function normalizeMockInput(input: string): string {
  const value = input.trim();
  if (/\s/.test(value) || (!value.includes(".") && !value.includes("://"))) {
    return `https://duckduckgo.com/?q=${encodeURIComponent(value)}`;
  }
  return value.includes("://") ? value : `https://${value}`;
}

export const browse = {
  open: (url: string) => call("browse_open", { url }),
  navigate: (url: string) => call("browse_navigate", { url }),
  back: () => call("browse_back"),
  forward: () => call("browse_forward"),
  reload: () => call("browse_reload"),
  stop: () => call("browse_stop"),
  external: (url: string) => call("browse_external", { url }),
  state: () => call<NavState>("browse_state"),
  close: () => call("browse_close"),
  zoom: (factor: number) => call("browse_zoom", { factor }),
  toggleReader: () => call("browse_reader_toggle"),
  clearData: () => call("browse_clear_data"),
  library: () => call<BrowserLibrary>("browse_library"),
  addBookmark: (url: string, title: string) => call<Bookmark>("browse_bookmark_add", { url, title }),
  removeBookmark: (id: string) => call("browse_bookmark_remove", { id }),
  clearHistory: () => call("browse_history_clear"),
  updateSettings: (settings: BrowserSettings) => call("browse_settings_update", { settings }),
  log: (message: string) => call("browse_log", { message }).catch(() => {}),
};

export const onState = (cb: (state: NavState) => void): Promise<UnlistenFn> =>
  inTauri ? listen<NavState>("rama://state", (event) => cb(event.payload)) : Promise.resolve(() => {});

export const onClosed = (cb: () => void): Promise<UnlistenFn> =>
  inTauri ? listen("rama://closed", () => cb()) : Promise.resolve(() => {});
