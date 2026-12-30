//! Back/forward stack. Pure Rust, no Tauri types, so it is unit-testable.

#[derive(Debug, Default)]
pub struct History {
    entries: Vec<String>,
    index: Option<usize>,
}

impl History {
    /// Record a page the webview has landed on.
    /// - Same as the current page: no-op.
    /// - Same as the next page (a forward navigation): just move the cursor.
    /// - Otherwise: drop any forward entries and append.
    pub fn visit(&mut self, url: &str) {
        match self.index {
            Some(i) if self.entries[i] == url => {}
            Some(i) if i + 1 < self.entries.len() && self.entries[i + 1] == url => {
                self.index = Some(i + 1);
            }
            Some(i) => {
                self.entries.truncate(i + 1);
                self.entries.push(url.to_owned());
                self.index = Some(i + 1);
            }
            None => {
                self.entries.push(url.to_owned());
                self.index = Some(0);
            }
        }
    }

    pub fn current(&self) -> Option<&str> {
        self.index.map(|i| self.entries[i].as_str())
    }

    pub fn can_go_back(&self) -> bool {
        matches!(self.index, Some(i) if i > 0)
    }

    pub fn can_go_forward(&self) -> bool {
        matches!(self.index, Some(i) if i + 1 < self.entries.len())
    }

    /// Move back one entry and return the URL to load, if any.
    pub fn back(&mut self) -> Option<&str> {
        let i = self.index?;
        if i == 0 {
            return None;
        }
        self.index = Some(i - 1);
        Some(self.entries[i - 1].as_str())
    }

    /// Move forward one entry and return the URL to load, if any.
    pub fn forward(&mut self) -> Option<&str> {
        let i = self.index?;
        if i + 1 >= self.entries.len() {
            return None;
        }
        self.index = Some(i + 1);
        Some(self.entries[i + 1].as_str())
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.index = None;
    }

    /// Forget back/forward entries but retain the currently displayed page.
    pub fn clear_except_current(&mut self) {
        let current = self.current().map(str::to_owned);
        self.entries = current.into_iter().collect();
        self.index = if self.entries.is_empty() { None } else { Some(0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visit_and_back_forward() {
        let mut h = History::default();
        h.visit("https://a.com");
        h.visit("https://b.com");
        h.visit("https://c.com");
        assert_eq!(h.current(), Some("https://c.com"));
        assert_eq!(h.back(), Some("https://b.com"));
        assert_eq!(h.back(), Some("https://a.com"));
        assert_eq!(h.back(), None);
        assert_eq!(h.forward(), Some("https://b.com"));
        // Navigation echo after forward should not disturb the stack.
        h.visit("https://b.com");
        assert!(h.can_go_forward());
        assert_eq!(h.current(), Some("https://b.com"));
    }

    #[test]
    fn new_visit_drops_forward_entries() {
        let mut h = History::default();
        h.visit("https://a.com");
        h.visit("https://b.com");
        h.back();
        h.visit("https://x.com");
        assert!(!h.can_go_forward());
        assert_eq!(h.current(), Some("https://x.com"));
    }

    #[test]
    fn duplicate_visit_is_noop() {
        let mut h = History::default();
        h.visit("https://a.com");
        h.visit("https://a.com");
        assert!(!h.can_go_back());
    }

    #[test]
    fn clear_resets() {
        let mut h = History::default();
        h.visit("https://a.com");
        h.clear();
        assert_eq!(h.current(), None);
    }

    #[test]
    fn clear_except_current_preserves_current_without_back_stack() {
        let mut h = History::default();
        h.visit("https://a.com");
        h.visit("https://b.com");
        h.visit("https://c.com");
        h.clear_except_current();
        assert_eq!(h.current(), Some("https://c.com"));
        assert!(!h.can_go_back());
        assert!(!h.can_go_forward());
    }
}
