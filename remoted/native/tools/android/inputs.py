"""Refuse to apply the Android-only links override to a different Rust ABI."""
import hashlib
import json
import os
from pathlib import Path
import sys
import tarfile
import tomllib


VERSIONS = {
    "nsh-core": "0.10.1",
    "nsh-ghostty": "0.10.0",
    "ghostty-vt": "0.9.0+ghostty-vt.1.0.1",
    "ghostty-vt-sys": "0.9.0+ghostty-vt.1.0.1",
}


def check_lock(lock, *, runner):
    packages = tomllib.loads(lock.read_text())["package"]
    versions = VERSIONS.copy()
    if runner:
        versions["nsh-platform-android"] = "0.10.1"
    for name, expected in versions.items():
        found = [p["version"] for p in packages if p["name"] == name]
        if found != [expected]:
            raise SystemExit(f"{lock}: expected only {name} {expected}, got {found}")


def check_manifest():
    app = json.loads(Path("nsh.json").read_text())
    android = app.get("android", {})
    if not (
        app.get("name") == "neko-terminal"
        and app.get("id") == "com.lazycat.neko.terminal"
        and app.get("localizedNames", {}).get("zh-Hans") == "小橘终端"
        and app.get("appearance") == "system"
        and app.get("theme") == "../client/src/ui/theme.json"
        and Path(app["theme"]).is_file()
        and app.get("icon") == "assets/neko.png"
        and Path(app["icon"]).is_file()
        and android.get("minSdk", 26) == 26
        and android.get("targetSdk") == 35
        and android.get("allowBackup") is False
    ):
        raise SystemExit("nsh.json, theme or icon does not match the Android contract in ANDROID.md")


def seed_cached_modules(cache):
    # NSH downloads missing modules itself. For offline builds, use only
    # archives whose hashes match the app's existing nsh.lock.
    home = Path(os.environ["NSH_HOME"]) / "nshms"
    for package in json.loads(Path("nsh.lock").read_text())["packages"]:
        if package.get("source") != "crates.io":
            continue
        name, version = package["name"], package["version"]
        archive = cache / f"{name}-{version}.crate"
        if not archive.is_file():
            continue
        if "sha256-" + hashlib.sha256(archive.read_bytes()).hexdigest() != package["checksum"]:
            raise SystemExit(f"checksum mismatch: {archive}")
        with tarfile.open(archive) as crate:
            crate.extractall(home, filter="data")
        (home / name).mkdir(exist_ok=True)
        (home / f"{name}-{version}").rename(home / name / version)


if __name__ == "__main__":
    prepare = sys.argv[2:] == ["--prepare"]
    check_lock(Path(sys.argv[1]), runner=not prepare)
    if prepare:
        check_manifest()
        if cache := os.getenv("NEKO_ANDROID_ARCHIVES"):
            seed_cached_modules(Path(cache))
