//! Only explicit user actions produce terminal input. Text (including a paste)
//! cannot contain terminal controls; only named keys or a line can add them.
pub(crate) struct Input(String);

impl Input {
    pub(crate) fn text(mut text: String, enter: bool) -> Option<Self> {
        if text.len() > 4096 - usize::from(enter) || text.chars().any(char::is_control) {
            return None;
        }
        if enter {
            text.push('\r');
        }
        (!text.is_empty()).then_some(Self(text))
    }

    pub(crate) fn key(key: &str) -> Option<Self> {
        // NSH reports hardware keys by their logical name. Keep the mapping to
        // terminal bytes here, independent of the one-way screen observer.
        let sequence = match key {
            "ArrowUp" => "\x1b[A",
            "ArrowDown" => "\x1b[B",
            "ArrowRight" => "\x1b[C",
            "ArrowLeft" => "\x1b[D",
            "Backspace" => "\x7f",
            "Tab" => "\t",
            "Escape" => "\x1b",
            "Enter" => "\r",
            "Home" => "\x1b[H",
            "End" => "\x1b[F",
            "Insert" => "\x1b[2~",
            "Delete" => "\x1b[3~",
            "PageUp" => "\x1b[5~",
            "PageDown" => "\x1b[6~",
            "F1" => "\x1bOP",
            "F2" => "\x1bOQ",
            "F3" => "\x1bOR",
            "F4" => "\x1bOS",
            "F5" => "\x1b[15~",
            "F6" => "\x1b[17~",
            "F7" => "\x1b[18~",
            "F8" => "\x1b[19~",
            "F9" => "\x1b[20~",
            "F10" => "\x1b[21~",
            "F11" => "\x1b[23~",
            "F12" => "\x1b[24~",
            _ => {
                let [letter @ b'A'..=b'Z'] = key.strip_prefix("Ctrl+")?.as_bytes() else {
                    return None;
                };
                return Some(Self(char::from(letter - b'@').to_string()));
            }
        };
        Some(Self(sequence.into()))
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}
