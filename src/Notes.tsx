import { memo, useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import { browse, type BrowserLibrary, type BrowserSettings } from "./api";

type Section = "home" | "bookmarks" | "history" | "notes" | "settings";
type Note = { id: string; text: string; createdAt: number };

const EMPTY_LIBRARY: BrowserLibrary = {
  bookmarks: [],
  history: [],
  settings: { blockTrackers: true, lazyMedia: true },
};
const NOTES_KEY = "rama-browser-notes-v1";
const URL_SPLIT = /(https?:\/\/[^\s]+)/g;

function readNotes(): Note[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(NOTES_KEY) ?? "[]");
    return Array.isArray(parsed) ? parsed.filter((item): item is Note =>
      !!item && typeof item.id === "string" && typeof item.text === "string" && typeof item.createdAt === "number",
    ) : [];
  } catch {
    return [];
  }
}

function hostOf(url: string): string {
  try { return new URL(url).hostname.replace(/^www\./, ""); }
  catch { return url; }
}

function displayDate(timestamp: number): string {
  if (!timestamp) return "Sample link";
  return new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" })
    .format(new Date(timestamp * 1000));
}

const SidebarItem = memo(function SidebarItem({
  active, label, icon, onClick,
}: { active: boolean; label: string; icon: string; onClick: () => void }) {
  return <button className={`nav-item${active ? " active" : ""}`} onClick={onClick}>
    <span className="nav-icon">{icon}</span><span>{label}</span>
  </button>;
});

const LinkRow = memo(function LinkRow({
  title, url, meta, onOpen, bookmarkId, onRemove, removeLabel = "Remove",
}: {
  title: string; url: string; meta: string; onOpen: (url: string) => void;
  bookmarkId?: string; onRemove?: (id: string) => void; removeLabel?: string;
}) {
  return <div className="link-row">
    <button className="link-main" onClick={() => onOpen(url)} title={`Open ${url}`}>
      <span className="site-mark">{hostOf(url).slice(0, 1).toUpperCase()}</span>
      <span className="link-copy"><strong>{title || hostOf(url)}</strong><small>{hostOf(url)} · {meta}</small></span>
      <span className="link-arrow">↗</span>
    </button>
    {onRemove && bookmarkId && <button className="icon-button row-remove" onClick={() => onRemove(bookmarkId)} title={removeLabel} aria-label={removeLabel}>×</button>}
  </div>;
});

function renderLinkedText(text: string, onOpen: (url: string) => void) {
  return text.split(URL_SPLIT).map((part, index) => index % 2 === 1
    ? <a key={`${index}-${part}`} href={part} onClick={(event) => { event.preventDefault(); onOpen(part); }}>{part}</a>
    : <span key={index}>{part}</span>);
}

export default function Notes() {
  const [section, setSection] = useState<Section>("home");
  const [library, setLibrary] = useState<BrowserLibrary>(EMPTY_LIBRARY);
  const [notes, setNotes] = useState<Note[]>(readNotes);
  const [address, setAddress] = useState("");
  const [noteDraft, setNoteDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<{ kind: "error" | "success"; text: string } | null>(null);

  const refreshLibrary = useCallback(async () => {
    try { setLibrary(await browse.library()); }
    catch (error) { setNotice({ kind: "error", text: String(error) }); }
  }, []);

  useEffect(() => {
    void refreshLibrary();
    const handleFocus = () => { void refreshLibrary(); };
    window.addEventListener("focus", handleFocus);
    document.addEventListener("visibilitychange", handleFocus);
    return () => {
      window.removeEventListener("focus", handleFocus);
      document.removeEventListener("visibilitychange", handleFocus);
    };
  }, [refreshLibrary]);
  useEffect(() => {
    try { localStorage.setItem(NOTES_KEY, JSON.stringify(notes.slice(0, 100))); }
    catch { setNotice({ kind: "error", text: "Notes could not be saved in local storage." }); }
  }, [notes]);

  const navigateTo = useCallback(async (url: string) => {
    const trimmed = url.trim();
    if (!trimmed) return;
    setBusy(true);
    setNotice(null);
    try {
      await browse.open(trimmed);
      setAddress("");
      await refreshLibrary();
    } catch (error) {
      setNotice({ kind: "error", text: String(error) });
    } finally { setBusy(false); }
  }, [refreshLibrary]);

  const submitAddress = (event: FormEvent) => {
    event.preventDefault();
    void navigateTo(address);
  };

  const addNote = useCallback(() => {
    const text = noteDraft.trim();
    if (!text) return;
    setNotes((current) => [{ id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`, text, createdAt: Date.now() }, ...current].slice(0, 100));
    setNoteDraft("");
    setNotice({ kind: "success", text: "Note saved on this device." });
  }, [noteDraft]);

  const removeBookmark = useCallback(async (id: string) => {
    try { await browse.removeBookmark(id); await refreshLibrary(); }
    catch (error) { setNotice({ kind: "error", text: String(error) }); }
  }, [refreshLibrary]);

  const updateSetting = useCallback(async (key: keyof BrowserSettings, value: boolean) => {
    const next = { ...library.settings, [key]: value };
    setLibrary((current) => ({ ...current, settings: next }));
    try { await browse.updateSettings(next); }
    catch (error) {
      setNotice({ kind: "error", text: String(error) });
      await refreshLibrary();
    }
  }, [library.settings, refreshLibrary]);

  const clearHistory = useCallback(async () => {
    try { await browse.clearHistory(); await refreshLibrary(); setNotice({ kind: "success", text: "Browsing history cleared." }); }
    catch (error) { setNotice({ kind: "error", text: String(error) }); }
  }, [refreshLibrary]);

  const clearBrowsingData = useCallback(async () => {
    if (!window.confirm("Clear cookies, site storage, HTTP cache, and service workers from the native webview data store? This may sign you out. Depending on your OS, other webviews sharing this profile may also be affected.")) return;
    try { await browse.clearData(); setNotice({ kind: "success", text: "The webview accepted the browsing-data clear request. Some engines complete deletion asynchronously." }); }
    catch (error) { setNotice({ kind: "error", text: `Open a page in Rama Browser first, then retry. ${String(error)}` }); }
  }, []);

  const recentHistory = useMemo(() => library.history.slice(0, 6), [library.history]);
  const recentBookmarks = useMemo(() => library.bookmarks.slice(0, 4), [library.bookmarks]);
  const activeTitle = {
    home: "Your browsing space", bookmarks: "Saved pages", history: "Recently visited",
    notes: "Your notes", settings: "Browser preferences",
  }[section];

  const navActions = useMemo<Record<Section, () => void>>(() => ({
    home: () => setSection("home"),
    bookmarks: () => setSection("bookmarks"),
    history: () => setSection("history"),
    notes: () => setSection("notes"),
    settings: () => setSection("settings"),
  }), []);
  const navItem = (key: Section, label: string, icon: string) => (
    <SidebarItem active={section === key} label={label} icon={icon} onClick={navActions[key]} />
  );

  return <div className="app-shell">
    <aside className="sidebar">
      <div className="brand-lockup"><div className="brand-mark">R</div><div><strong>Rama</strong><small>Browser</small></div></div>
      <div className="nav-group-label">WORKSPACE</div>
      <nav className="primary-nav">
        {navItem("home", "Overview", "⌂")}
        {navItem("bookmarks", "Bookmarks", "☆")}
        {navItem("history", "History", "◷")}
        {navItem("notes", "Notes", "▤")}
      </nav>
      <div className="sidebar-bottom">
        <div className="privacy-mini"><span className={`privacy-dot${library.settings.blockTrackers ? "" : " off"}`} /> <div><strong>Privacy protection</strong><small>{library.settings.blockTrackers ? "Tracker guard is on" : "Tracker guard is off"}</small></div></div>
        {navItem("settings", "Settings", "⚙")}
        <div className="sidebar-foot">RAMA · DESKTOP WORKSPACE</div>
      </div>
    </aside>

    <main className="main-panel">
      <header className="topbar">
        <div className="breadcrumbs"><span>Rama</span><span className="crumb-slash">/</span><strong>{activeTitle}</strong></div>
        <div className="top-actions"><span className="local-badge"><span /> Local workspace</span><button className="avatar-button" title="Rama Browser">R</button></div>
      </header>

      <div className="content-scroll">
        <div className="page-heading"><div><p className="eyebrow">YOUR PERSONAL WEB SPACE</p><h1>{activeTitle}</h1><p className="page-subtitle">A focused place for the links, pages, and ideas you keep close.</p></div>
          <div className="today-stamp">{new Intl.DateTimeFormat(undefined, { weekday: "short", month: "short", day: "numeric" }).format(new Date())}</div>
        </div>

        {section === "home" && <>
          <section className="search-hero">
            <div className="search-title"><span className="search-orbit">⌕</span><div><strong>Where to next?</strong><small>Open a website or search the web</small></div></div>
            <form className="home-search" onSubmit={submitAddress}>
              <span className="search-prefix">↗</span>
              <input value={address} onChange={(event) => setAddress(event.target.value)} placeholder="Search or enter a website address" aria-label="Search or enter a website address" />
              <button type="submit" disabled={busy || !address.trim()}>{busy ? "Opening…" : "Go"}<span>↗</span></button>
            </form>
            <div className="search-hint"><span>↵</span> Enter to open <span className="hint-separator">·</span> Plain text searches with DuckDuckGo</div>
          </section>

          <section className="stat-grid">
            <div className="stat-card"><span className="stat-icon purple">☆</span><div><strong>{library.bookmarks.length}</strong><small>Saved bookmarks</small></div></div>
            <div className="stat-card"><span className="stat-icon blue">◷</span><div><strong>{library.history.length}</strong><small>Recent visits</small></div></div>
            <div className="stat-card"><span className="stat-icon amber">▤</span><div><strong>{notes.length}</strong><small>Personal notes</small></div></div>
          </section>

          <div className="dashboard-grid">
            <section className="panel-card">
              <div className="panel-heading"><div><h2>Quick access</h2><p>Your saved places</p></div><button className="text-action" onClick={() => setSection("bookmarks")}>All bookmarks <span>→</span></button></div>
              {recentBookmarks.length ? <div className="link-list">{recentBookmarks.map((item) => <LinkRow key={item.id} title={item.title} url={item.url} meta="Bookmarked" onOpen={navigateTo} bookmarkId={item.id} onRemove={removeBookmark} />)}</div>
                : <div className="empty-state"><span>☆</span><strong>No bookmarks yet</strong><small>Save pages from the browser toolbar to find them here.</small></div>}
            </section>
            <section className="panel-card">
              <div className="panel-heading"><div><h2>Recent activity</h2><p>Pick up where you left off</p></div><button className="text-action" onClick={() => setSection("history")}>View history <span>→</span></button></div>
              {recentHistory.length ? <div className="link-list">{recentHistory.map((item) => <LinkRow key={`${item.url}-${item.visitedAt}`} title={hostOf(item.url)} url={item.url} meta={displayDate(item.visitedAt)} onOpen={navigateTo} />)}</div>
                : <div className="empty-state"><span>◷</span><strong>Nothing here yet</strong><small>Pages you visit in the popup appear in this list.</small></div>}
            </section>
          </div>

          <section className="bottom-banner"><div className="banner-symbol">✳</div><div><strong>Thoughtful browsing, by design.</strong><p>Your bookmarks, history, and notes stay in your local app data. External pages do not receive Rama app permissions.</p></div><button className="text-action" onClick={() => setSection("settings")}>Privacy settings <span>→</span></button></section>
        </>}

        {section === "bookmarks" && <section className="panel-card full-panel"><div className="panel-heading"><div><h2>All bookmarks</h2><p>{library.bookmarks.length} saved pages</p></div></div>
          {library.bookmarks.length ? <div className="link-list">{library.bookmarks.map((item) => <LinkRow key={item.id} title={item.title} url={item.url} meta={displayDate(item.createdAt)} onOpen={navigateTo} bookmarkId={item.id} onRemove={removeBookmark} />)}</div>
            : <div className="empty-state"><span>☆</span><strong>Your saved pages will live here</strong><small>Open a page and use the star button in the browser toolbar.</small></div>}
        </section>}

        {section === "history" && <section className="panel-card full-panel"><div className="panel-heading"><div><h2>Browsing history</h2><p>Up to 300 recent page visits are kept on this device.</p></div><button className="subtle-button" onClick={() => void clearHistory()} disabled={!library.history.length}>Clear history</button></div>
          {library.history.length ? <div className="link-list">{library.history.map((item, index) => <LinkRow key={`${item.url}-${item.visitedAt}-${index}`} title={hostOf(item.url)} url={item.url} meta={displayDate(item.visitedAt)} onOpen={navigateTo} />)}</div>
            : <div className="empty-state"><span>◷</span><strong>Your history is clear</strong><small>Pages opened in the browser popup will appear here.</small></div>}
        </section>}

        {section === "notes" && <section className="notes-layout">
          <div className="panel-card note-composer"><div className="panel-heading"><div><h2>Capture a thought</h2><p>Keep useful context alongside your links.</p></div></div>
            <textarea value={noteDraft} onChange={(event) => setNoteDraft(event.target.value)} placeholder="Write a note, paste a link, save an idea…" rows={5} />
            <div className="composer-footer"><span>Notes are stored locally in this app.</span><button className="primary-button" onClick={addNote} disabled={!noteDraft.trim()}>Save note <span>↗</span></button></div>
          </div>
          <div className="note-list">{notes.length ? notes.map((note) => <article className="note-card" key={note.id}><div className="note-meta"><span>NOTE</span><time>{displayDate(Math.floor(note.createdAt / 1000))}</time><button className="icon-button" onClick={() => setNotes((current) => current.filter((item) => item.id !== note.id))} aria-label="Delete note">×</button></div><p>{renderLinkedText(note.text, navigateTo)}</p></article>)
            : <div className="panel-card empty-state"><span>▤</span><strong>No notes yet</strong><small>Use this space for snippets, reminders, and useful links.</small></div>}</div>
        </section>}

        {section === "settings" && <div className="settings-stack">
          <section className="panel-card setting-panel"><div className="panel-heading"><div><h2>Performance & privacy</h2><p>Lightweight browser enhancements.</p></div><span className="settings-tag">LOCAL PROFILE</span></div>
            <div className="setting-row"><div className="setting-icon">◈</div><div className="setting-copy"><strong>Tracker host guard</strong><p>Block known ad and analytics hosts on top-level navigation and best-effort script requests. This is not a complete subresource filter.</p></div><button className={`toggle ${library.settings.blockTrackers ? "on" : ""}`} role="switch" aria-checked={library.settings.blockTrackers} aria-label="Toggle tracker host guard" onClick={() => void updateSetting("blockTrackers", !library.settings.blockTrackers)}><span /></button></div>
            <div className="setting-row"><div className="setting-icon">↘</div><div className="setting-copy"><strong>Lazy media hints</strong><p>Add cautious lazy-loading hints to below-the-fold images and iframes. The preference applies immediately to the current page and future navigations.</p></div><button className={`toggle ${library.settings.lazyMedia ? "on" : ""}`} role="switch" aria-checked={library.settings.lazyMedia} aria-label="Toggle lazy media hints" onClick={() => void updateSetting("lazyMedia", !library.settings.lazyMedia)}><span /></button></div>
          </section>
          <section className="panel-card setting-panel"><div className="panel-heading"><div><h2>Site data</h2><p>Controls provided by the native webview engine.</p></div></div>
            <div className="setting-row"><div className="setting-icon">⌫</div><div className="setting-copy"><strong>Clear cookies, cache & site storage</strong><p>Clears cookies, local/session storage, IndexedDB, HTTP cache, and service workers from the native data store. Scope can include other webviews sharing the profile, depending on the OS.</p></div><button className="subtle-button danger-button" onClick={() => void clearBrowsingData()}>Clear data</button></div>
          </section>
          <section className="panel-card info-panel"><strong>About native networking</strong><p>HTTP/2, HTTP/3, TLS, DNS caching, connection reuse, GPU compositing, and the core HTTP cache are provided by the system webview (WebView2, WKWebView, or WebKitGTK) and vary by OS/runtime. Rama does not proxy page traffic through a second HTTP client.</p></section>
        </div>}

        {notice && <div className={`notice ${notice.kind}`} role="status"><span>{notice.kind === "error" ? "!" : "✓"}</span>{notice.text}<button onClick={() => setNotice(null)} aria-label="Dismiss">×</button></div>}
        <footer className="page-footer"><span>Rama Browser</span><span>Private by default · Built for focus</span></footer>
      </div>
    </main>
  </div>;
}
