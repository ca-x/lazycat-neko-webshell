use super::*;
use crate::protocol::identity;
use std::{
    os::unix::fs::{PermissionsExt, symlink},
    process::Command,
};

// GIO caches the user directories. Isolate the whole process, not just the
// desktop file, and never change HOME for another test or the user's account.
#[test]
fn isolated_user_association() {
    if let Some(root) = env::var_os("NEKO_TEST_XDG") {
        return xdg_child(Path::new(&root));
    }
    let root = tempfile::tempdir().unwrap();
    let out = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "protocol::association::tests::isolated_user_association",
            "--nocapture",
        ])
        .env_clear()
        .env("HOME", root.path())
        .env("XDG_DATA_HOME", root.path().join("数据 目录"))
        .env("XDG_CONFIG_HOME", root.path().join("config"))
        .env("XDG_CONFIG_DIRS", root.path().join("none"))
        .env("XDG_DATA_DIRS", root.path().join("none"))
        .env("GIO_USE_VFS", "local")
        .env("LANG", "C.UTF-8")
        .env("PATH", "/usr/bin:/bin")
        .env("NEKO_TEST_XDG", root.path())
        .output()
        .unwrap();
    assert!(
        out.status.success() && root.path().join("done").exists(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn app(id: &str, scheme: &str, exe: &Path) -> PathBuf {
    let file = gio::glib::user_data_dir().join("applications").join(id);
    fs::write(&file, format!("[Desktop Entry]\nType=Application\nName=Test\nExec=\"{}\" %u\nMimeType=x-scheme-handler/{scheme};\n",exe.display())).unwrap();
    DesktopAppInfo::from_filename(&file)
        .unwrap()
        .set_as_default_for_type(&format!("x-scheme-handler/{scheme}"))
        .unwrap();
    // This helper simulates a different application changing the association.
    // Start testing our own actions only once GIO sees that external change.
    for _ in 0..100 {
        if gio::AppInfo::default_for_uri_scheme(scheme)
            .and_then(|app| app.id())
            .is_some_and(|selected| selected == id)
        {
            return file;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("GIO did not observe the {scheme} test fixture");
}

fn xdg_child(root: &Path) {
    assert_eq!(gio::glib::user_data_dir(), root.join("数据 目录"));
    assert_eq!(gio::glib::user_config_dir(), root.join("config"));
    let dir = root.join("小橘 绿色版");
    let apps = gio::glib::user_data_dir().join("applications");
    let desktop = apps.join(ID);
    fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("neko-terminal");
    fs::copy("/usr/bin/true", &exe).unwrap();
    let check = |action, state| assert_eq!(update(action, &exe).unwrap().state, state, "{action}");
    check("check", "missing");
    assert!(!desktop.exists());
    fs::create_dir_all(&apps).unwrap();
    let other = app(
        "other.desktop",
        "neoko-terminal",
        Path::new("/usr/bin/true"),
    );
    let mime = gio::glib::user_config_dir().join("mimeapps.list");
    fs::write(&mime, format!("# retained\n[Default Applications]\n{MIME}=other.desktop;third.desktop;\ntext/plain=viewer.desktop;\n[Added Associations]\n{MIME}=other.desktop;\n")).unwrap();
    check("check", "other");
    check("register", "registered");
    assert_eq!(
        fs::read_to_string(&desktop).unwrap(),
        entry(exe.to_str().unwrap())
    );
    let moved = root.join("第二 位置");
    fs::rename(&dir, &moved).unwrap();
    let exe = moved.join("neko-terminal");
    let check = |action, state| assert_eq!(update(action, &exe).unwrap().state, state, "{action}");
    check("check", "repair");
    check("repair", "registered");
    check("unregister", "other");
    assert!(!desktop.exists());
    assert_eq!(current().unwrap().filename(), Some(other.clone()));
    let config = fs::read_to_string(&mime).unwrap();
    assert!(config.contains("# retained") && config.contains("text/plain=viewer.desktop;"));
    assert!(
        config.contains(&format!("{MIME}=other.desktop;third.desktop;")) && !config.contains(ID)
    );
    fs::remove_file(&mime).unwrap();
    symlink(&other, &mime).unwrap();
    assert!(update("register", &exe).is_none() && !desktop.exists() && mime.is_symlink());
    fs::remove_file(&mime).unwrap();
    fs::write(&mime, "invalid config").unwrap();
    assert!(update("register", &exe).is_none() && !desktop.exists());
    assert_eq!(fs::read_to_string(&mime).unwrap(), "invalid config");
    fs::write(&mime, &config).unwrap();
    check("register", "registered");
    fs::rename(&exe, moved.join("gone")).unwrap();
    let other_install = moved.join("new");
    fs::create_dir(&other_install).unwrap();
    let copy = other_install.join("neko-terminal");
    fs::copy("/usr/bin/true", &copy).unwrap();
    assert_eq!(update("unregister", &copy).unwrap().state, "other");
    assert!(!fs::read_to_string(&mime).unwrap().contains(ID));
    fs::rename(moved.join("gone"), &exe).unwrap();
    check("register", "registered");
    app(
        "other.desktop",
        "neoko-terminal",
        Path::new("/usr/bin/true"),
    );
    check("unregister", "other");
    symlink(&other, &desktop).unwrap();
    check("register", "foreign");
    check("unregister", "foreign");
    assert!(desktop.is_symlink());
    fs::remove_file(&desktop).unwrap();
    fs::write(&desktop, "unmanaged").unwrap();
    check("repair", "foreign");
    assert_eq!(fs::read_to_string(&desktop).unwrap(), "unmanaged");
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o775)).unwrap();
    assert!(update("register", &exe).is_none());

    let ming = moved.join("ming");
    fs::copy("/usr/bin/sleep", &ming).unwrap();
    let nsh = moved.join("nsh");
    fs::create_dir(&nsh).unwrap();
    fs::write(nsh.join("app.json"), "{}").unwrap();
    fs::write(nsh.join("bundle.nshc"), "original").unwrap();
    app("app.minghub.ming.portable.desktop", "ming", &ming);
    let before = identity::manage("inspect", "").unwrap();
    assert_eq!(before.path, ming.to_str().unwrap());
    assert!(!before.trusted && !before.pinned);
    let mut child = Command::new(&ming).arg("6").spawn().unwrap();
    let peer = || identity::peer(child.id() as i32).filter(|p| p.verified());
    assert!(peer().is_none());
    assert!(identity::manage("confirm", "mismatch").is_none());
    assert!(
        identity::manage("confirm", &before.identity)
            .unwrap()
            .trusted
    );
    assert!(peer().is_some());
    fs::write(nsh.join("bundle.nshc"), "replacement").unwrap();
    assert!(peer().is_none());
    assert!(identity::manage("confirm", &before.identity).is_none());
    let new = identity::manage("inspect", "").unwrap();
    assert!(new.pinned && !new.trusted);
    identity::manage("confirm", &new.identity).unwrap();
    assert!(peer().is_some());
    identity::manage("forget", "").unwrap();
    assert!(peer().is_none());
    identity::manage("confirm", &new.identity).unwrap();
    fs::rename(&ming, moved.join("old-ming")).unwrap();
    fs::copy("/usr/bin/sleep", &ming).unwrap();
    assert!(!identity::manage("inspect", "").unwrap().trusted);
    assert!(peer().is_none());
    child.kill().unwrap();
    child.wait().unwrap();
    fs::write(root.join("done"), "ok").unwrap();
}
