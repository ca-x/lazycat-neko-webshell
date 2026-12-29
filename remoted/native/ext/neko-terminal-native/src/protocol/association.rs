//! User consent controls the association, not peer authentication. A distinct
//! desktop ID avoids shadowing the system package when the user moves a copy.
mod mime;
use super::{AssociationStatus, files};
use gio::prelude::*;
use gio_unix::DesktopAppInfo;
use std::{
    env, fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const ID: &str = "com.lazycat.neko.terminal-portable.desktop";
const MIME: &str = "x-scheme-handler/neoko-terminal";
const MARKER: &str = "X-Neko-Managed-By=com.lazycat.neko.terminal";

fn executable() -> Option<PathBuf> {
    // Never point the desktop at a dev host (which requires --bundle), a
    // describe/test binary or the short-lived FUSE mount of an AppImage.
    let exe = env::current_exe().ok()?;
    if env::var_os("NSH_APP_DIR").is_some()
        || exe.file_name()? != "neko-terminal"
        || !exe.parent()?.join("nsh/bundle.nshc").is_file()
    {
        return None;
    }
    Some(exe)
}

fn verify_files(exe: &Path) -> Option<()> {
    let dir = exe.parent()?.join("nsh");
    for name in ["app.json", "bundle.nshc"] {
        files::open(&dir.join(name), 64 << 20)?;
    }
    (files::stamp(&fs::metadata("/proc/self/exe").ok()?)
        == files::stamp(&files::checked(exe, false)?))
    .then_some(())
}

fn entry(exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=小橘终端\nNoDisplay=true\nTerminal=false\nExec=\"{exe}\" %u\nMimeType={MIME};\nX-Neko-Terminal-Version=1\n{MARKER}\n"
    )
}

fn current() -> Option<DesktopAppInfo> {
    gio::AppInfo::default_for_uri_scheme("neoko-terminal")?
        .downcast()
        .ok()
}

fn status(state: &str, owned: bool) -> AssociationStatus {
    AssociationStatus {
        state: state.into(),
        owned,
    }
}

pub(super) fn manage(action: &str) -> Option<AssociationStatus> {
    if env::var_os("APPIMAGE").is_some() || env::var_os("APPDIR").is_some() {
        return Some(status("appimage", false));
    }
    let Some(exe) = executable() else {
        return Some(status("unavailable", false));
    };
    verify_files(&exe)?;
    update(action, &exe)
}

fn update(action: &str, exe: &Path) -> Option<AssociationStatus> {
    let name = exe.to_str()?;
    let file = files::checked(exe, false)?;
    if !files::safe_string(name)
        || !file.is_file()
        || file.len() > 512 << 20
        || file.mode() & 0o111 == 0
        || file.mode() & 0o6000 != 0
    {
        return None;
    }
    let desktop = gio::glib::user_data_dir().join("applications").join(ID);
    let expected = entry(name);
    let old = match desktop.symlink_metadata() {
        Ok(_) => match files::text(&desktop) {
            Some(text)
                if text.starts_with("[Desktop Entry]\n")
                    && text.ends_with(&format!("\n{MARKER}\n"))
                    && text.matches("[Desktop Entry]").count() == 1 =>
            {
                Some(text)
            }
            _ => return Some(status("foreign", false)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    let owned = old.is_some();
    match action {
        "check" => {
            let app = current();
            let state = if owned {
                if old.as_deref() == Some(&expected)
                    && app.and_then(|a| a.filename()).as_ref() == Some(&desktop)
                {
                    "registered"
                } else {
                    "repair"
                }
            } else if let Some(app) = app {
                if app.string("X-Neko-Terminal-Version").as_deref() == Some("1")
                    && app
                        .string("Exec")
                        .is_some_and(|v| v == format!("{name} %u") || v == format!("\"{name}\" %u"))
                {
                    "external"
                } else {
                    "other"
                }
            } else {
                "missing"
            };
            Some(status(state, owned))
        }
        "register" | "repair" => {
            files::write(&desktop, &expected, owned)?;
            let ok = DesktopAppInfo::from_filename(&desktop).is_some()
                && mime::associate(true).is_some();
            if !ok {
                if let Some(text) = old {
                    files::write(&desktop, &text, true)?;
                } else {
                    fs::remove_file(desktop).ok()?;
                }
                return None;
            }
            // GIO invalidates its desktop/MIME cache via a file monitor. The
            // first read can still name the previous app after both atomic
            // writes. Recheck only on that mismatch, on the blocking worker;
            // never repeat the writes or infer success from the files alone.
            let mut result = update("check", exe)?;
            for ms in [10, 25, 50, 100, 200] {
                if result.state != "repair" {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(ms));
                result = update("check", exe)?;
            }
            Some(result)
        }
        "unregister" if owned => {
            mime::associate(false)?;
            fs::remove_file(desktop).ok()?;
            update("check", exe)
        }
        "unregister" => update("check", exe),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
