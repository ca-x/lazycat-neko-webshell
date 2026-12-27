//! GIO's set_as_default_for_type replaces the user's entire default list.
//! Prepend just our ID instead; removal must also work after Exec disappears.
use super::{ID, MIME, files};
use gio::glib::{self, KeyFile, KeyFileFlags};
use std::io::ErrorKind;

pub(super) fn associate(register: bool) -> Option<()> {
    let path = glib::user_config_dir().join("mimeapps.list");
    let data = match path.symlink_metadata() {
        Ok(_) => Some(files::read_text(&path, 1 << 20)?),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    let config = KeyFile::new();
    if let Some(text) = &data {
        config
            .load_from_data(
                text,
                KeyFileFlags::KEEP_COMMENTS | KeyFileFlags::KEEP_TRANSLATIONS,
            )
            .ok()?;
    }
    let mut changed = false;
    for group in [
        "Default Applications",
        "Added Associations",
        "Removed Associations",
    ] {
        let add = register && group != "Removed Associations";
        let previous = config.value(group, MIME).unwrap_or_default();
        let mut ids = previous
            .split(';')
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>();
        if !add && !ids.contains(&ID) {
            continue;
        }
        ids.retain(|id| *id != ID);
        if add {
            ids.insert(0, ID);
        }
        if ids.is_empty() {
            config.remove_key(group, MIME).ok()?;
        } else {
            config.set_value(group, MIME, &format!("{};", ids.join(";")));
        }
        changed = true;
    }
    if changed {
        let output = config.to_data();
        if output.len() > 1 << 20 {
            return None;
        }
        files::write(&path, &output, data.is_some())?;
    }
    Some(())
}
