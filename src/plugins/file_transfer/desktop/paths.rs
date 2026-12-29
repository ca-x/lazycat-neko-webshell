use std::path::PathBuf;

pub(super) fn printable(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 4096
        && !s.chars().any(|c| {
            c.is_control()
                || matches!(c,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

pub(super) fn dropped(uri: &str) -> Option<PathBuf> {
    let url = reqwest::Url::parse(uri).ok()?;
    if !uri.starts_with("file:///")
        || uri.starts_with("file:////")
        || uri.contains('\\')
        || !printable(uri)
        || url.host().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let path = url.to_file_path().ok()?;
    let text = path.to_str()?;
    (path.is_absolute() && printable(text) && !text.starts_with("//") && !text.starts_with(r"\\"))
        .then_some(path)
}

pub(super) fn dialect(local: bool) -> &'static str {
    if local {
        if cfg!(windows) {
            return "cmd";
        }
        if let Ok(shell) = std::env::var("SHELL") {
            match shell.rsplit('/').next() {
                Some("fish") => return "fish",
                Some("pwsh") => return "powershell",
                _ => (),
            }
        }
    }
    "posix"
}

// One argument only. Reject paths the chosen shell could expand even in quotes.
pub(super) fn quote(path: &str, shell: &str) -> Option<String> {
    if !printable(path) {
        return None;
    }
    let text = match shell {
        "posix" => format!("'{}'", path.replace('\'', "'\\''")),
        "fish" => format!("'{}'", path.replace('\\', "\\\\").replace('\'', "\\'")),
        "powershell" if !path.contains(['‘', '’', '‚', '‛']) => {
            format!("'{}'", path.replace('\'', "''"))
        }
        "cmd" if !path.contains(['\"', '%', '!']) => format!("\"{path}\""),
        _ => return None,
    };
    (text.len() <= 4095).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arguments_are_shell_specific_and_never_commands() {
        assert_eq!(
            quote("/家/a b'$(date)", "posix").unwrap(),
            r"'/家/a b'\''$(date)'"
        );
        assert_eq!(quote(r"/a\b'c", "fish").unwrap(), r"'/a\\b\'c'");
        assert_eq!(quote(r"C:\a b'c", "powershell").unwrap(), r"'C:\a b''c'");
        assert_eq!(quote(r"C:\a & b", "cmd").unwrap(), r#""C:\a & b""#);
        assert!(quote("a%PATH%", "cmd").is_none());
        assert!(quote("a’b", "powershell").is_none());
        for path in ["a\nb", "a\rb", "a\x1b[2J", "a\u{202e}b", "a\u{0085}b"] {
            assert!(quote(path, "posix").is_none());
        }
        for uri in [
            "https://example.com/a",
            "file://other/a",
            "file:///a%0Ab",
            "file:///a?b",
            "file:////srv/share",
        ] {
            assert!(dropped(uri).is_none(), "{uri}");
        }
        #[cfg(unix)]
        assert_eq!(
            dropped("file:///tmp/a%20b%23c").unwrap(),
            PathBuf::from("/tmp/a b#c")
        );
    }
}
