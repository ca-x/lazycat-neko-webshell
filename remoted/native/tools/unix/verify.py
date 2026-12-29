"""Test and inspect an unsigned NSH desktop build on Linux x64 or macOS ARM64."""

import argparse
import filecmp
import gzip
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib

# Use the same source snapshot, assets and runner.lock as the Windows job.
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import tinyasr
from windows.verify import AGENT_ICONS, APP_ID, FONT_ROOT, FONTS, NAME, REMOTED, require, stage


# NSH 0.10.1 drops non-alphanumerics from the Unix executable, not the package name.
EXECUTABLE = "nekoterminal"
HOSTS = {"linux": ("linux", "x86_64-unknown-linux-gnu"), "darwin": ("macos", "aarch64-apple-darwin")}
HEADLESS = (
    "App.test.tsx", "Workspace.test.tsx", "Protocol.test.tsx",
    "Zellij.test.tsx", "WhiteNoise.test.tsx",
    "TerminalWorkspace.test.tsx", "Backends.test.tsx", "Ssh.test.tsx", "Remote.test.tsx",
    "FileTransfer.test.tsx", "Tools.test.tsx", "Settings.test.tsx", "AiChat.test.tsx", "TinyAsr.test.tsx",
)


def check_archive(root):
    # Check the entire tarball against the inspected tree, without extracting it.
    archive = root.with_suffix(".tar.gz")
    files = {f.relative_to(root.parent).as_posix(): f for f in root.rglob("*") if f.is_file()}
    with gzip.open(archive) as stream, tarfile.open(fileobj=stream, mode="r|") as tar:
        for member in tar:
            if member.isdir():
                continue
            file = files.pop(member.name, None)
            require(file and member.isfile(), f"Unexpected tar entry: {member.name}")
            if file in (root / NAME, root / "neko-tinyasr"):
                require(member.mode & 0o100, "Tar runner is not executable")
            require(member.size == file.stat().st_size and tar.extractfile(member).read() == file.read_bytes(),
                    f"Tar content differs: {member.name}")
        # tar stops at its own end marker, before gzip checks the trailer.
        while stream.read(65536):
            pass
    require(not files, f"Missing tar entries: {list(files)}")


def inspect_package(work, config, target):
    out = work / "out"
    tinyasr.verify(out, work / "target", target)
    if target == "macos":
        root = out / f"{NAME}.app/Contents"
        executable = root / "MacOS" / EXECUTABLE
        resources = root / "Resources/nsh"
        plist = plistlib.loads((root / "Info.plist").read_bytes())
        expected = {"NSMicrophoneUsageDescription": config["macos"]["infoPlist"]["NSMicrophoneUsageDescription"],
                    "CFBundleIdentifier": APP_ID, "CFBundleExecutable": EXECUTABLE, "CFBundleName": NAME,
                    "CFBundleShortVersionString": config["version"], "CFBundleVersion": str(config["build"]),
                    "CFBundlePackageType": "APPL", "CFBundleIconFile": "AppIcon"}
        for key, value in expected.items():
            require(plist.get(key) == value, f"Wrong Info.plist {key}")
        icon = (root / "Resources/AppIcon.icns").read_bytes()
        require(icon[:4] == b"icns" and int.from_bytes(icon[4:8], "big") == len(icon) > 8, "Invalid ICNS")
        with executable.open("rb") as f:
            require(f.read(8) == b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01", "Expected ARM64 Mach-O")
    else:
        root = out / NAME
        executable = root / NAME
        resources = root / "nsh"
        with executable.open("rb") as f:
            header = f.read(20)
        require(header[:6] == b"\x7fELF\x02\x01" and header[18:20] == b"\x3e\x00", "Expected x86-64 ELF")
        desktop = (root / f"{APP_ID}.desktop").read_text(encoding="utf-8").splitlines()
        require({"Type=Application", f"Exec={NAME}", f"Icon={APP_ID}"}.issubset(desktop), "Invalid desktop entry")
        icon = (root / f"{APP_ID}.png").read_bytes()
        require(icon.startswith(b"\x89PNG\r\n\x1a\n") and icon[12:24] == b"IHDR" + (256).to_bytes(4, "big") * 2
                and b"IEND" in icon[-12:], "Expected a 256x256 PNG icon")
        check_archive(root)

    runners = list((work / "target/runner").glob(f"nsh-app-*-{target}-app"))
    require(len(runners) == 1 and os.access(executable, os.X_OK) and filecmp.cmp(runners[0], executable, shallow=False),
            f"Expected the freshly built {target} app runner")
    info = json.loads((resources / "app.json").read_bytes())
    for key in ("id", "name", "version"):
        require(info.get(key) == config[key], f"Wrong packaged {key}")
    require((resources / "bundle.nshc").stat().st_size > 0, "Empty NSH bundle")
    icons = list((work / "remoted" / AGENT_ICONS).glob("*.svg"))
    require(icons, "Missing Agent icons in build input")
    assets = {"agents": icons, "fonts": [work / FONT_ROOT / f for f in FONTS],
              "themes": [work / "remoted/themes/catalog.json"]}
    for group, sources in assets.items():
        for src in sources:
            packed = resources / "assets/@neko-terminal-native" / group / src.name
            require(src.stat().st_size and filecmp.cmp(src, packed, shallow=False), f"Wrong packaged asset: {packed}")
    print(f"Verified {target}: {APP_ID} {info['version']}, runner, bundle, icons, themes, fonts and licenses")


def environment(work):
    # No desktop session, SSH agent, provider keys, NSH runtime or compiler overrides.
    keys = ("PATH", "LANG", "LC_ALL", "TMPDIR", "SDKROOT", "DEVELOPER_DIR", "RUSTUP_TOOLCHAIN",
            "CARGO_BUILD_JOBS", "CARGO_NET_OFFLINE", "GHOSTTY_RELEASE_DIR", "ZIG", "PKG_CONFIG_PATH",
            "PKG_CONFIG_SYSROOT_DIR", "LIBRARY_PATH")
    env = {key: os.environ[key] for key in keys if key in os.environ}
    (work / "user").mkdir(mode=0o700)
    env.update(HOME=str(work / "user"), SHELL="/bin/sh", NSH_HOME=str(work / "home"), NSH_CACHE=str(work / "cache"),
               RUSTUP_HOME=os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup")),
               CARGO_HOME=os.environ.get("CARGO_HOME", str(Path.home() / ".cargo")),
               CARGO_TARGET_DIR=str(work / "target"), CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0",
               CARGO_PROFILE_RUNNER_LTO="off", CARGO_PROFILE_RUNNER_CODEGEN_UNITS="16",
               CARGO_PROFILE_RUNNER_OPT_LEVEL="1")
    return env


def normalized_test_lock(text):
    # Only `nsh test` unifies host features in the generated workspace's -hack
    # crate. All packages, versions, checksums and other edges must still match.
    lock = tomllib.loads(text)
    for package in lock["package"]:
        if package["name"].startswith("nsh-app-") and package["name"].endswith("-hack"):
            package.pop("dependencies", None)
    return lock


def package_macos(work, config):
    # The bundle has changed since NSH packaged it: sign from the inside out.
    # Ad hoc only. No Developer ID, notarization or access to a login keychain.
    out = work / "out"
    app = out / f"{NAME}.app"
    entitlements = work / "audio.plist"
    entitlements.write_bytes(plistlib.dumps(config["macos"]["entitlements"]))
    subprocess.run(["codesign", "--force", "--sign", "-", app / "Contents/MacOS/neko-tinyasr"], check=True)
    subprocess.run(["codesign", "--force", "--sign", "-", "--entitlements", entitlements, app], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
    subprocess.run(["ditto", "-c", "-k", "--keepParent", app, out / f"{NAME}.zip"], check=True)


def verify(work, nsh, release):
    print(f"Staging in {work}", flush=True)
    target, triple = HOSTS[sys.platform]
    app, config, locks = stage(work)
    env = environment(work)
    if release:
        for key in ("CARGO_PROFILE_RUNNER_LTO", "CARGO_PROFILE_RUNNER_CODEGEN_UNITS", "CARGO_PROFILE_RUNNER_OPT_LEVEL"):
            env.pop(key)
    # NSH otherwise recompiles every dev dependency at -O3 for headless tests.
    (work / ".cargo").mkdir()
    (work / ".cargo/config.toml").write_text('[profile.dev.package."*"]\nopt-level = 0\ndebug = false\n', encoding="utf-8")
    runner = app / ".nsh/rust-describe/Cargo.lock"
    tests = app / ".nsh/rust/Cargo.lock"
    tests.parent.mkdir()
    shutil.copyfile(runner, tests)
    expected = normalized_test_lock(locks[runner])

    def run(*cmd, cwd=app, capture=False):
        print("+", *cmd, flush=True)
        result = subprocess.run(cmd, cwd=cwd, env=env, check=True, text=True, stdout=subprocess.PIPE if capture else None)
        for path, text in locks.items():
            require(path.read_text(encoding="utf-8") == text, f"Lock changed: {path}; see UNIX.md")
        if capture:
            print(result.stdout.strip(), flush=True)
            return result.stdout.strip()

    require(run(nsh, "--version", capture=True).split()[:2] == ["nsh", "0.10.1"], "Expected NSH 0.10.1")
    rust = run("rustc", "-vV", capture=True).splitlines()
    require(f"host: {triple}" in rust and "release: 1.101.0" in rust, f"Expected Rust 1.101.0 ({triple})")
    if target == "linux":
        require(run(env.get("ZIG", "zig"), "version", capture=True) == "0.17.1", "Expected Zig 0.17.1")

    # Local fixtures only: mock hc / SockAPI, SFTP over pipes, direct and AI
    # over loopback. Never discover a user's servers or launch the desktop.
    run("cargo", "test", "--locked", "--lib", "--", "local::", "managed::", "files::", "remote::",
        "observer::", "session::", "plugins::desktop::",
        cwd=app / "ext/neko-terminal-native")
    run(nsh, "check")
    for fixture in HEADLESS:
        require((app / fixture).is_file(), f"Missing headless suite: {fixture}")
        run(nsh, "test", fixture)
        require(normalized_test_lock(tests.read_text(encoding="utf-8")) == expected,
                f"Headless test dependencies changed: {tests}; see UNIX.md")
    # Drop the separate dev/test builds before linking the package on hosted runners.
    run("cargo", "clean", "--profile", "dev", "--target-dir", work / "target", cwd=app / "ext/neko-terminal-native")
    arch = ["--arch", "arm64"] if target == "macos" else []
    run(nsh, "package", "--target", target, *arch, "--out", work / "out", "-v")
    tinyasr.package(work / "out", work / "target", target, run)
    inspect_package(work, config, target)
    if release and target == "macos":
        package_macos(work, config)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--nsh", default="nsh", help="NSH 0.10.1 executable")
    parser.add_argument("--work", type=Path, help="new directory outside the checkout; keep the build for inspection")
    parser.add_argument("--release", action="store_true", help="NSH release profile, ad hoc sign and archive macOS")
    args = parser.parse_args()
    require(sys.platform in HOSTS, "Run on Linux x64 or macOS ARM64")
    nsh = shutil.which(args.nsh)
    require(nsh, "NSH 0.10.1 not found; specify --nsh")
    nsh = Path(nsh).resolve()
    work = (args.work or Path(tempfile.gettempdir())).resolve()
    require(not work.is_relative_to(REMOTED.parent), "Choose a directory outside the checkout")
    if args.work:
        work.mkdir(mode=0o700, parents=True, exist_ok=False)
        verify(work, nsh, args.release)
    else:
        with tempfile.TemporaryDirectory(prefix="neko-unix-", dir=work) as tmp:
            verify(Path(tmp), nsh, args.release)


if __name__ == "__main__":
    main()
