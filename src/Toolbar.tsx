import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { browse, onState, type Bookmark, type NavState } from "./api";

const initial: NavState = {
  url: null,
  canGoBack: false,
  canGoForward: false,
  loading: false,
  slow: false,
  open: true,
};

/** Compact browser chrome; page traffic stays inside the native webview engine. */
export default function Toolbar() {
  const [nav, setNav] = useState<NavState>(initial);
  const [address, setAddress] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [savedBookmark, setSavedBookmark] = useState<Bookmark | null>(null);
  const [readerOn, setReaderOn] = useState(false);
  const [zoom, setZoom] = useState(1);
  const editing = useRef(false);
  const addrRef = useRef<HTMLInputElement>(null);
  const previousUrl = useRef<string | null>(null);

  const syncBookmark = useCallback(async (url: string | null) => {
    if (!url) { setSavedBookmark(null); return; }
    try {
      const data = await browse.library();
      setSavedBookmark(data.bookmarks.find((item) => item.url === url) ?? null);
    } catch { setSavedBookmark(null); }
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let alive = true;
    const apply = (state: NavState) => {
      if (!alive) return;
      if (previousUrl.current !== state.url) {
        previousUrl.current = state.url;
        setReaderOn(false);
        void syncBookmark(state.url);
      }
      if (state.loading) setReaderOn(false);
      setNav(state);
      if (!editing.current) setAddress(state.url ?? "");
    };
    browse.state().then(apply).catch((reason) => setError(String(reason)));
    onState(apply).then((stop) => { if (alive) unlisten = stop; else stop(); });
    return () => { alive = false; unlisten?.(); };
  }, [syncBookmark]);

  const run = useCallback((promise: Promise<unknown>) => promise
    .then(() => setError(null))
    .catch((reason) => {
      const message = String(reason);
      setError(message);
      void browse.log(message);
    }), []);

  const toggleBookmark = useCallback(async () => {
    if (!nav.url) return;
    try {
      if (savedBookmark) {
        await browse.removeBookmark(savedBookmark.id);
        setSavedBookmark(null);
      } else {
        const title = (() => { try { return new URL(nav.url!).hostname.replace(/^www\./, ""); } catch { return nav.url!; } })();
        const bookmark = await browse.addBookmark(nav.url, title);
        setSavedBookmark(bookmark);
      }
      setError(null);
    } catch (reason) { setError(String(reason)); }
  }, [nav.url, savedBookmark]);

  const changeZoom = useCallback((next: number) => {
    const value = Math.max(0.5, Math.min(2, Math.round(next * 100) / 100));
    setZoom(value);
    void run(browse.zoom(value));
  }, [run]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      if (mod && key === "l") {
        event.preventDefault(); addrRef.current?.focus(); addrRef.current?.select();
      } else if (mod && key === "r") {
        event.preventDefault(); void run(browse.reload());
      } else if (mod && key === "d") {
        event.preventDefault(); void toggleBookmark();
      } else if (mod && (key === "+" || key === "=")) {
        event.preventDefault(); changeZoom(zoom + 0.1);
      } else if (mod && key === "-") {
        event.preventDefault(); changeZoom(zoom - 0.1);
      } else if (mod && key === "0") {
        event.preventDefault(); changeZoom(1);
      } else if (event.altKey && event.key === "ArrowLeft") {
        event.preventDefault(); void run(browse.back());
      } else if (event.altKey && event.key === "ArrowRight") {
        event.preventDefault(); void run(browse.forward());
      } else if (event.key === "Escape") {
        event.preventDefault();
        if (document.activeElement === addrRef.current) {
          setAddress(nav.url ?? ""); addrRef.current?.blur();
        } else { void run(browse.close()); }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [nav.url, zoom, run, toggleBookmark, changeZoom]);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    editing.current = false;
    addrRef.current?.blur();
    void run(browse.navigate(address));
  };

  const copyLink = async () => {
    if (!nav.url) return;
    try {
      await navigator.clipboard.writeText(nav.url);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1100);
    } catch (reason) { setError(String(reason)); }
  };

  const toggleReader = () => {
    void run(browse.toggleReader().then(() => setReaderOn((value) => !value)));
  };

  return <div className="toolbar-shell">
    <div className="toolbar">
      <div className="nav-bar">
        <div className="nav-controls">
          <button className="tool-button" onClick={() => void run(browse.back())} disabled={!nav.canGoBack} title="Back · Alt+←">‹</button>
          <button className="tool-button" onClick={() => void run(browse.forward())} disabled={!nav.canGoForward} title="Forward · Alt+→">›</button>
          {nav.loading
            ? <button className="tool-button stop-button" onClick={() => void run(browse.stop())} title="Stop loading">×</button>
            : <button className="tool-button" onClick={() => void run(browse.reload())} title="Reload · ⌘R">↻</button>}
        </div>

        <form onSubmit={submit} className={`address-bar${nav.loading ? " is-loading" : ""}`}>
          <span className="address-shield" title="External page · isolated webview">◈</span>
          <input ref={addrRef} value={address} onChange={(event) => setAddress(event.target.value)}
            onFocus={() => { editing.current = true; }} onBlur={() => { editing.current = false; }}
            spellCheck={false} autoCapitalize="off" autoCorrect="off" placeholder="Search or enter address · ⌘L" />
          {nav.loading && <span className="address-spinner" aria-label="Loading" />}
        </form>
      </div>

      {nav.loading && <span className={`load-state${nav.slow ? " slow" : ""}`}>{nav.slow ? "Taking longer…" : "Loading"}</span>}
      <div className="tool-actions">
        <button className={`tool-button${savedBookmark ? " selected" : ""}`} onClick={() => void toggleBookmark()} disabled={!nav.url} title="Save bookmark · ⌘D">{savedBookmark ? "★" : "☆"}</button>
        <button className={`tool-button reader-button${readerOn ? " selected" : ""}`} onClick={toggleReader} disabled={!nav.url} title="Toggle reader mode">Aa</button>
        <div className="zoom-group"><button className="tool-button" onClick={() => changeZoom(zoom - 0.1)} disabled={zoom <= 0.5} title="Zoom out">−</button><span>{Math.round(zoom * 100)}%</span><button className="tool-button" onClick={() => changeZoom(zoom + 0.1)} disabled={zoom >= 2} title="Zoom in">+</button></div>
        <button className="tool-button copy-button" onClick={() => void copyLink()} disabled={!nav.url} title="Copy link">{copied ? "✓" : "⧉"}</button>
        <button className="external-button" onClick={() => nav.url && void run(browse.external(nav.url))} disabled={!nav.url}>Open externally ↗</button>
      </div>
    </div>
    {nav.loading && <div className={`load-track${nav.slow ? " slow" : ""}`}><span /></div>}
    {error && <button className="toolbar-error" onClick={() => setError(null)} title={error}>⚠ {error}</button>}
  </div>;
}
