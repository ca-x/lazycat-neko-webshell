"""Build and inspect an unsigned NSH Windows package in a fresh staging tree."""

import argparse
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import tomllib
import zipfile

TOOLS = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(TOOLS.parent))
import tinyasr

REMOTED = TOOLS.parents[2]
TARGET = "x86_64-pc-windows-msvc"
NAME = "neko-terminal"
APP_ID = "com.lazycat.neko.terminal"
FONT_ROOT = Path("src/frontend/public/fonts")
AGENT_ICONS = Path("client/src/ui/icons/agents")
FONTS = (
    "preinstalled/HackNerdFontMono-Regular.ttf",
    "preinstalled/SymbolsNerdFontMono-Regular.ttf",
    "preinstalled/MapleMono-NF-CN-Regular.ttf",
    "licenses/Hack-LICENSE.txt",
    "licenses/NerdFontsSymbolsOnly-LICENSE.txt",
    "preinstalled/MapleMono-NF-CN-LICENSE.txt",
)


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def ignore_build_files(directory, names):
    ignored = {"target", ".nsh", ".cargo", "node_modules"}
    if Path(directory) == REMOTED / "native":
        ignored.add("tools")  # Verification scripts, not src/desktop/tools.
    return ignored.intersection(names)


def stage(work):
    # The extension is separate; Cargo resolves all remoted workspace members,
    # including its Linux-only direct dependency, even when targeting Windows.
    root = work / "remoted"
    root.mkdir()
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(REMOTED / name, root / name)
    for name in ("native", "protocol", "transport", "direct", "themes"):
        shutil.copytree(REMOTED / name, root / name, ignore=ignore_build_files)
    # Shared extension sources, without the provider's Cargo workspace.
    for path in (
        "crates/program-status",
        "crates/hc-client",
        "src/plugins/file_transfer",
        "crates/plugin",
        "src/plugins/ai_chat",
        "src/plugins/pomodoro",
        "src/plugins/terminal_diagnostics",
        "src/plugins/tinyasr",
        "src/plugins/white_noise",
        "src/plugins/zellij",
    ):
        shutil.copytree(REMOTED.parent / path, work / path, ignore=ignore_build_files)
    # Only offline assets and platform-neutral presenters, no browser or legacy app.
    theme = Path("client/src/ui/theme.json")
    (root / theme).parent.mkdir(parents=True)
    shutil.copyfile(REMOTED / theme, root / theme)
    shutil.copytree(REMOTED / AGENT_ICONS, root / AGENT_ICONS)
    for path in (Path("src/frontend/src/herdr-activity.ts"), Path("src/frontend/src/herdr-agent-icons.ts"),
                 Path("src/herdr_socket_contract.json"), Path("src/herdr/native_input.rs"),
                 Path("remoted/host/src/herdr/transport.rs"), Path("remoted/host/src/hc/launch.rs"),
                 Path("remoted/host/src/hc/fixture.py"),
                 Path("src/plugin/asr/model.rs")):
        (work / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REMOTED.parent / path, work / path)
    for file in FONTS:
        path = FONT_ROOT / file
        (work / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REMOTED.parent / path, work / path)

    app = root / "native"
    config = json.loads((app / "nsh.json").read_text(encoding="utf-8"))
    require((config["name"], config["id"], config["icon"]) == (NAME, APP_ID, "assets/neko.png"),
            "Unexpected Windows identity or icon in nsh.json")
    require((app / config["icon"]).is_file(), "Missing assets/neko.png")

    # NSH 0.10.1 generates another workspace, not covered by the extension lock.
    runner = app / ".nsh/rust-describe/Cargo.lock"
    runner.parent.mkdir(parents=True)
    shutil.copyfile(TOOLS / "runner.lock", runner)
    extension = app / "ext/neko-terminal-native/Cargo.lock"
    for lock in (extension, runner):
        packages = tomllib.loads(lock.read_text(encoding="utf-8"))["package"]
        for name, version in (("nsh-core", "0.10.1"), ("nsh-base", "0.10.1"),
                              ("nsh-macros", "0.10.1"), ("nsh-ghostty", "0.10.0"),
                              ("ghostty-vt", "0.9.0+ghostty-vt.1.0.1"),
                              ("ghostty-vt-sys", "0.9.0+ghostty-vt.1.0.1")):
            actual = [p["version"] for p in packages if p["name"] == name]
            require(actual == [version], f"{lock}: expected only {name} {version}, got {actual}")
    locks = {p: p.read_text(encoding="utf-8") for p in (runner, extension, app / "nsh.lock")}
    return app, config, locks


def inspect_zip(work, config):
    # Native Cargo builds directly under target/; xwin adds the target triple.
    target = work / "target" if sys.platform == "win32" else work / "target" / TARGET
    runners = list((target / "runner").glob("nsh-app-*-windows-app.exe"))
    require(len(runners) == 1, "Expected one app-specific Windows runner")
    tinyasr.verify(work / "out", work / "target", "windows")
    archive = work / "out" / f"{NAME}.zip"
    with zipfile.ZipFile(archive) as z:
        require(z.testzip() is None, f"Corrupt ZIP: {archive}")
        for original, packed in tinyasr.files(work / "out", work / "target", "windows"):
            require(z.read(packed.relative_to(work / "out").as_posix()) == original.read_bytes(), f"Wrong {packed}")
        exe = z.read(f"{NAME}/{NAME}.exe")
        require(exe == (archive.parent / NAME / f"{NAME}.exe").read_bytes(), "ZIP and packaged EXE differ")
        # Only native packaging modifies the copied PE to embed Windows resources.
        if sys.platform != "win32":
            require(exe == runners[0].read_bytes(), "ZIP does not contain the compiled runner")
        pe = struct.unpack_from("<I", exe, 0x3C)[0]
        require(exe[:2] == b"MZ" and exe[pe:pe + 4] == b"PE\0\0", "Not a Windows PE")
        machine, magic, subsystem = (struct.unpack_from("<H", exe, pe + offset)[0]
                                     for offset in (4, 24, 24 + 68))
        require((machine, magic, subsystem) == (0x8664, 0x20B, 2), "Expected AMD64 PE32+ GUI")
        resources = f"{NAME}/nsh"
        info = json.loads(z.read(f"{resources}/app.json"))
        for key in ("name", "id", "version"):
            require(info[key] == config[key], f"Wrong packaged {key}: {info[key]}")
        require(z.getinfo(f"{resources}/bundle.nshc").file_size > 0, "Empty NSH bundle")
        icon = z.read(f"{resources}/icon.ico")
        require(icon[:4] == b"\0\0\1\0" and int.from_bytes(icon[4:6], "little") > 0,
                "Expected a Windows icon")
        for file in FONTS:
            source = work / FONT_ROOT / file
            packed = f"{resources}/assets/@neko-terminal-native/fonts/{source.name}"
            require(z.read(packed) == source.read_bytes(), f"Wrong packaged asset: {packed}")
        icons = list((work / "remoted" / AGENT_ICONS).glob("*.svg"))
        require(icons, "Missing Agent icons in build input")
        for source in icons:
            packed = f"{resources}/assets/@neko-terminal-native/agents/{source.name}"
            require(z.read(packed) == source.read_bytes(), f"Wrong packaged asset: {packed}")
        catalog = "themes/catalog.json"
        require(z.read(f"{resources}/assets/@neko-terminal-native/{catalog}") ==
                (work / "remoted" / catalog).read_bytes(), "Wrong terminal theme catalog")
    print(f"Verified {archive}: AMD64 PE32+ GUI, {info['id']} {info['version']}, "
          "bundle, application and Agent icons, themes, fonts and licenses")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--nsh", default="nsh", help="NSH 0.10.1 executable")
    parser.add_argument("--work", type=Path, help="new directory to create (default: temporary directory)")
    parser.add_argument("--from-source", action="store_true", help="Windows host only: build libghostty-vt with Zig 0.17.1")
    parser.add_argument("--release", action="store_true", help="Keep the NSH runner's release optimizations")
    args = parser.parse_args()
    windows = sys.platform == "win32"
    require(windows or sys.platform == "linux", "Run on Windows x64 or cross-build on Linux with cargo-xwin")
    require(windows or not args.from_source, "Building libghostty-vt from source for MSVC requires a Windows host")
    nsh = shutil.which(args.nsh)
    require(nsh, "NSH 0.10.1 not found; specify --nsh")
    nsh = str(Path(nsh).resolve())
    work = args.work.resolve() if args.work else Path(tempfile.mkdtemp(prefix="nw-"))
    if args.work:
        require(not work.is_relative_to(REMOTED), "Use a work directory outside remoted")
        work.mkdir(parents=True, exist_ok=False)
    print(f"Working directory: {work}", flush=True)
    app, config, locks = stage(work)

    # Never inherit an unrelated lib, checkout, prebuilt host or build target.
    env = {k: v for k, v in os.environ.items() if not k.startswith("GHOSTTY_") or k == "GHOSTTY_RELEASE_DIR"}
    for key in ("NSH_RUNTIME", "NSH_TSC", "CARGO_BUILD_TARGET", "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS",
                "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER", "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"):
        env.pop(key, None)
    env.setdefault("NSH_HOME", str(work / "home"))
    env.setdefault("NSH_CACHE", str(work / "cache"))
    env.update(CARGO_TARGET_DIR=str(work / "target"), CARGO_PROFILE_DEV_DEBUG="0")
    if not args.release:
        env.update(CARGO_PROFILE_RUNNER_LTO="off", CARGO_PROFILE_RUNNER_CODEGEN_UNITS="16",
                   CARGO_PROFILE_RUNNER_OPT_LEVEL="1")

    def output(*cmd):
        text = subprocess.check_output(cmd, cwd=app, env=env, text=True).strip()
        print(text, flush=True)
        return text

    def run(*cmd, cwd=app):
        print("+", *cmd, flush=True)
        subprocess.run(cmd, cwd=cwd, env=env, check=True)
        # NSH's own Cargo calls don't take --locked. Never accept a re-resolution.
        for path, expected in locks.items():
            require(path.read_text(encoding="utf-8") == expected, f"Lock changed: {path}; see WINDOWS.md")

    require(output(nsh, "--version").split()[:2] == ["nsh", "0.10.1"], "Expected nsh 0.10.1")
    rustc = output("rustc", "-vV")
    if windows:
        require(f"host: {TARGET}" in rustc.splitlines(), f"Expected a {TARGET} Rust host")
    else:
        output("cargo", "xwin", "--version")
    if args.from_source or not windows:  # Linux also compiles the host-only describe program.
        require(output(env.get("ZIG", "zig"), "version") == "0.17.1", "Expected Zig 0.17.1")
    if args.from_source:
        env["GHOSTTY_VT_FROM_SOURCE"] = "1"
    else:
        env["GHOSTTY_VT_PREBUILT_MSVC"] = "1"
        if windows:  # cargo-xwin selects lld-link itself. MS link.exe rejects this archive.
            env["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER"] = "rust-lld"

    extension = app / "ext/neko-terminal-native"
    if windows:
        run("cargo", "test", "--locked", cwd=extension)
        run(nsh, "check")
    else:
        run("cargo", "xwin", "test", "--locked", "--target", TARGET, "--no-run", cwd=extension)
    run(nsh, "package", "--target", "windows", "--out", work / "out", "-v")
    tinyasr.package(work / "out", work / "target", "windows", run)
    inspect_zip(work, config)


if __name__ == "__main__":
    main()
