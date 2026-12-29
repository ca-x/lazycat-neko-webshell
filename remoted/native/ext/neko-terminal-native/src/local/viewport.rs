//! Scoped capabilities of a single local VT. Do not expose Ghostty's raw
//! write, reset, paste or screen-text methods to TSX.
use nsh_core::prelude::*;
use nsh_ghostty::{GhosttyTerminal, GhosttyTerminalApi};

#[derive(Clone)]
pub struct LocalTerminalApi(
    pub(super) ComponentRef<GhosttyTerminal>,
    pub(super) crate::files::Slot,
    pub(super) std::rc::Rc<dyn Fn(&str) -> bool>,
);

// The user reviews the exact snippet before sending it. Reject, rather than
// silently truncate, a large selection. Do not import invisible overrides.
fn printable_quote(mut text: String) -> Option<String> {
    if text.len() > 16 * 1024 {
        return None;
    }
    text.retain(|c| {
        matches!(c, '\n' | '\t')
            || !(c.is_control() || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'))
    });
    Some(text)
}

// Only whole visible rows. Reject an oversized suffix instead of cutting
// through a UTF-8 sequence or quietly dropping part of a command.
pub(crate) fn context_quote(screen: String) -> Option<String> {
    let start = screen
        .rmatch_indices('\n')
        .nth(23)
        .map_or(0, |(i, _)| i + 1);
    let tail = &screen[start..];
    if tail.len() > 8 * 1024 {
        return None;
    }
    printable_quote(tail.to_owned())
}

#[methods]
impl LocalTerminalApi {
    /// References only the file picked for this pane. Never submits a command.
    pub fn file(&self, action: String, argument: String) -> String {
        self.1
            .dispatch(&action, &argument, |quoted| (self.2)(quoted))
    }

    /// Explicitly quote the current plain-text selection. Empty if absent,
    /// null if too large. No clipboard, screen fallback or remote observer.
    pub fn quote_selection(&self) -> Option<String> {
        let Some(api) = self.0.api::<GhosttyTerminalApi>() else {
            return Some(String::new());
        };
        printable_quote(api.selection_text())
    }

    /// Explicitly quote up to 24 visible rows, never the scrollback buffer.
    /// Do not select, copy, scroll, or change the terminal's focus.
    pub fn quote_context(&self) -> Option<String> {
        let Some(api) = self.0.api::<GhosttyTerminalApi>() else {
            return Some(String::new());
        };
        if api.cols().saturating_mul(api.rows()) > 128 * 1024 {
            return None;
        }
        context_quote(api.screen_text())
    }

    /// Search this screen and its scrollback. An empty query removes highlights.
    pub fn search(&self, query: String) -> u32 {
        let Some(api) = self.0.api::<GhosttyTerminalApi>() else {
            return 0;
        };
        if query.is_empty() || query.len() > 1024 {
            api.clear_search();
            return 0;
        }
        api.search(query)
    }

    /// Advance through matches in Ghostty's native search order.
    pub fn find_match(&self, older: bool) {
        if let Some(api) = self.0.api::<GhosttyTerminalApi>() {
            if older {
                api.find_next();
            } else {
                api.find_prev();
            }
        }
    }

    /// Scroll only the viewport, not the application running inside it.
    pub fn scroll_to_edge(&self, bottom: bool) {
        if let Some(api) = self.0.api::<GhosttyTerminalApi>() {
            if bottom {
                api.scroll_to_bottom();
            } else {
                api.scroll_to_top();
            }
        }
    }

    /// Select the scrollback and current screen, without accessing the clipboard.
    pub fn select_all(&self) {
        if let Some(api) = self.0.api::<GhosttyTerminalApi>() {
            api.select_all();
        }
    }

    /// Keep the current screen, running process, modes and input untouched.
    pub fn clear_history(&self) {
        if let Some(api) = self.0.api::<GhosttyTerminalApi>() {
            api.clear_scrollback();
        }
    }
}

#[test]
fn quotes_are_plain_text_and_never_partial() {
    assert_eq!(
        printable_quote("  界\r\n\t\u{202e}x\u{2069}\x00".into()).as_deref(),
        Some("  界\n\tx")
    );
    assert!(printable_quote("a".repeat(16 * 1024)).is_some());
    assert!(printable_quote("界".repeat(5462)).is_none());
}

#[test]
fn context_is_a_bounded_plain_viewport_tail() {
    let rows = (0..25).map(|i| format!("行{i}")).collect::<Vec<_>>();
    assert_eq!(context_quote(rows.join("\n")), Some(rows[1..].join("\n")));
    assert_eq!(
        context_quote("\u{202e}行\x00\t\u{2066}2".into()).as_deref(),
        Some("行\t2")
    );
    assert!(context_quote("a".repeat(8192)).is_some());
    assert!(context_quote("界".repeat(2731)).is_none());
}
