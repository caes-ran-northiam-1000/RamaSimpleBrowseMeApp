//! Input normalization and host policy. No Tauri types here.

use std::{collections::HashSet, sync::OnceLock};
use url::Url;

/// Hosts are normalized once into a hash set. Suffix matching also catches subdomains.
const BLOCKED_HOSTS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "google-analytics.com",
    "adservice.google.com",
    "adnxs.com",
    "adsrvr.org",
    "adform.net",
    "adcolony.com",
    "advertising.com",
    "bidswitch.net",
    "criteo.com",
    "criteo.net",
    "demdex.net",
    "everesttech.net",
    "exelator.com",
    "hotjar.com",
    "scorecardresearch.com",
    "matomo.cloud",
    "mixpanel.com",
    "openx.net",
    "outbrain.com",
    "pubmatic.com",
    "quantserve.com",
    "rubiconproject.com",
    "taboola.com",
    "teads.tv",
    "track.adform.net",
    "tradedoubler.com",
    "yieldmo.com",
    "zemanta.com",
];

static HOST_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();

fn blocked_hosts() -> &'static HashSet<&'static str> {
    HOST_SET.get_or_init(|| BLOCKED_HOSTS.iter().map(|host| host.trim()).collect())
}

/// Convert a URL-like input into a web URL. Inputs with spaces become a DuckDuckGo search.
pub fn normalize(input: &str) -> Result<Url, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Address is empty".into());
    }

    let looks_like_search = trimmed.chars().any(char::is_whitespace)
        || (!trimmed.contains('.') && !trimmed.contains("://") && !trimmed.starts_with("localhost"));
    let candidate = if looks_like_search {
        let mut search = Url::parse("https://duckduckgo.com/").expect("static search URL is valid");
        search.query_pairs_mut().append_pair("q", trimmed);
        search
    } else if trimmed.contains("://") {
        Url::parse(trimmed).map_err(|e| format!("Invalid address: {e}"))?
    } else {
        Url::parse(&format!("https://{trimmed}")).map_err(|e| format!("Invalid address: {e}"))?
    };

    match candidate.scheme() {
        "http" | "https" => {
            if !candidate.username().is_empty() || candidate.password().is_some() {
                return Err("URLs containing embedded credentials are not allowed".into());
            }
            if candidate.host_str().is_none() {
                return Err("Address must include a valid host".into());
            }
            Ok(candidate)
        }
        other => Err(format!("Unsupported scheme: {other}")),
    }
}

pub fn is_blocked(url: &Url) -> bool {
    let Some(host) = url.host_str() else { return false };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let rules = blocked_hosts();
    let mut candidate = host.as_str();
    loop {
        if rules.contains(candidate) { return true; }
        let Some((_, suffix)) = candidate.split_once('.') else { break };
        candidate = suffix;
    }
    false
}

/// Page-side guard for script-initiated requests only. It is intentionally described as
/// best-effort: Tauri's standard navigation callback does not expose every subresource request.
pub fn request_guard_script() -> &'static str {
    r#"(() => {
      if (window.__ramaRequestGuardInstalled) return;
      window.__ramaRequestGuardInstalled = true;
      const blocked = new Set([
        'doubleclick.net','googlesyndication.com','google-analytics.com','adservice.google.com',
        'adnxs.com','adsrvr.org','adform.net','adcolony.com','advertising.com','bidswitch.net',
        'criteo.com','criteo.net','demdex.net','everesttech.net','exelator.com','hotjar.com',
        'scorecardresearch.com','matomo.cloud','mixpanel.com','openx.net','outbrain.com',
        'pubmatic.com','quantserve.com','rubiconproject.com','taboola.com','teads.tv',
        'tradedoubler.com','yieldmo.com','zemanta.com'
      ]);
      const isBlocked = (value) => {
        if (!window.__ramaBlockTrackers) return false;
        try {
          const host = new URL(value, location.href).hostname.toLowerCase().replace(/\.$/, '');
          return [...blocked].some(rule => host === rule || host.endsWith('.' + rule));
        } catch (_) { return false; }
      };
      const originalFetch = window.fetch;
      window.fetch = function(input, init) {
        const target = typeof input === 'string' || input instanceof URL ? input : input.url;
        if (isBlocked(target)) return Promise.reject(new DOMException('Blocked by Rama privacy rules', 'AbortError'));
        return originalFetch.call(this, input, init);
      };
      const originalOpen = XMLHttpRequest.prototype.open;
      XMLHttpRequest.prototype.open = function(method, url, ...rest) {
        this.__ramaBlocked = isBlocked(url);
        if (this.__ramaBlocked) return;
        return originalOpen.call(this, method, url, ...rest);
      };
      const originalSend = XMLHttpRequest.prototype.send;
      XMLHttpRequest.prototype.send = function(...args) {
        if (this.__ramaBlocked) return;
        return originalSend.apply(this, args);
      };
      if (navigator.sendBeacon) {
        const originalBeacon = navigator.sendBeacon.bind(navigator);
        navigator.sendBeacon = (url, data) => isBlocked(url) ? true : originalBeacon(url, data);
      }
    })();"#
}

/// A conservative document-start hint: only defer media clearly below the initial viewport.
pub fn lazy_media_script() -> &'static str {
    r#"(() => {
      if (window.__ramaLazyMediaInstalled) return;
      window.__ramaLazyMediaInstalled = true;
      const apply = (node) => {
        if (!window.__ramaLazyMediaEnabled || !(node instanceof Element)) return;
        const media = node.matches('img, iframe') ? [node] : Array.from(node.querySelectorAll?.('img, iframe') || []);
        for (const item of media) {
          if (item.hasAttribute('loading')) continue;
          const box = item.getBoundingClientRect?.();
          if (box && box.top > Math.max(window.innerHeight * 1.25, 700)) item.setAttribute('loading', 'lazy');
        }
      };
      window.__ramaApplyLazyMedia = () => apply(document.documentElement);
      const start = () => {
        apply(document.documentElement);
        const observer = new MutationObserver(records => {
          for (const record of records) for (const node of record.addedNodes) apply(node);
        });
        observer.observe(document.documentElement, { childList: true, subtree: true });
      };
      if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
      else start();
    })();"#
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_https_when_missing() {
        assert_eq!(normalize("example.com").unwrap().as_str(), "https://example.com/");
    }

    #[test]
    fn keeps_http() { assert!(normalize("http://example.com").is_ok()); }

    #[test]
    fn treats_plain_words_as_searches() {
        let url = normalize("Rama browser performance").unwrap();
        assert_eq!(url.host_str(), Some("duckduckgo.com"));
        assert!(url.query().unwrap().contains("Rama"));
    }

    #[test]
    fn rejects_other_schemes() {
        assert!(normalize("javascript:alert(1)").is_err());
        assert!(normalize("file:///etc/passwd").is_err());
    }

    #[test]
    fn rejects_embedded_credentials() {
        assert!(normalize("https://user:pass@example.com").is_err());
    }

    #[test]
    fn rejects_empty() { assert!(normalize("   ").is_err()); }

    #[test]
    fn blocks_hosts_and_subdomains() {
        assert!(is_blocked(&Url::parse("https://ad.doubleclick.net/x").unwrap()));
        assert!(is_blocked(&Url::parse("https://doubleclick.net/").unwrap()));
        assert!(is_blocked(&Url::parse("https://deep.sub.hotjar.com/").unwrap()));
        assert!(!is_blocked(&Url::parse("https://notdoubleclick.net.example.com/").unwrap()));
        assert!(!is_blocked(&Url::parse("https://example.com/").unwrap()));
    }
}
