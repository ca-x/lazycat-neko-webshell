"""Add the independent Rust recognizer to an unsigned desktop package before distribution."""
import argparse
import filecmp
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import zipfile

ROOT = Path(__file__).resolve().parents[3]
NAME = "neko-terminal"
WINDOWS = "x86_64-pc-windows-msvc"
LICENSES = ("tinyasr-GPL-3.0.txt", "tinyasr-NOTICE.txt", "tinyasr-models-EXCEPTION.txt", "silero-vad-MIT.txt")


def files(out, build, target):
    base = out / NAME
    tools, resources = base, base
    if target == "macos":
        app = base.with_suffix(".app") / "Contents"
        tools, resources = app / "MacOS", app / "Resources"
    if target == "windows" and sys.platform != "win32":
        build = build / WINDOWS
    executable = "neko-tinyasr.exe" if target == "windows" else "neko-tinyasr"
    yield build / "release" / executable, tools / executable
    for filename in LICENSES:
        yield ROOT / "src/frontend/public/licenses" / filename, resources / "licenses" / filename


def verify(out, build, target):
    for src, dst in files(out, build, target):
        if not src.stat().st_size or not filecmp.cmp(src, dst, shallow=False):
            raise SystemExit(f"Unexpected TinyASR package content: {dst}")
    _, binary = next(files(out, build, target))
    with binary.open("rb") as stream:
        magic = {"windows": b"MZ", "linux": b"\x7fELF", "macos": b"\xcf\xfa\xed\xfe\x0c\0\0\x01"}[target]
        if stream.read(len(magic)) != magic or (target != "windows" and not os.access(binary, os.X_OK)):
            raise SystemExit(f"Invalid TinyASR executable: {binary}")


def refresh_installer(out, run):
    # NSH's generated .iss recursively installs the packaged directory. Never
    # leave a previously compiled installer that lacks the new files.
    setup = out / f"{NAME}-setup.exe"
    if not setup.is_file():
        return
    setup.unlink()
    candidates = [shutil.which(command) for command in ("ISCC.exe", "iscc")]
    for key in ("ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"):
        if key in os.environ:
            for prefix in ("", "Programs"):
                candidates.append(Path(os.environ[key]) / prefix / "Inno Setup 6/ISCC.exe")
    compiler = next((p for p in candidates if p and Path(p).is_file()), None)
    if not compiler:
        raise SystemExit("Cannot rebuild installer with TinyASR: missing ISCC.exe")
    run(compiler, "/Q", f"/O{out}", out / f"{NAME}.iss")


def package(out, build, target, run):
    args = ["cargo", "build", "--locked", "--release", "-p", "neko-tinyasr",
            "--manifest-path", ROOT / "Cargo.toml", "--target-dir", build]
    if target == "windows" and sys.platform != "win32":
        args.insert(1, "xwin")
        args.extend(["--target", WINDOWS])
    run(*args)
    for src, dst in files(out, build, target):
        if not dst.parent.is_dir() and dst.parent.name != "licenses":
            raise SystemExit(f"Missing NSH package in {out}")
        dst.parent.mkdir(exist_ok=True)
        shutil.copy2(src, dst)
    verify(out, build, target)
    base = out / NAME
    if target == "windows":
        with zipfile.ZipFile(base.with_suffix(".zip"), "w", zipfile.ZIP_DEFLATED) as archive:
            for item in sorted(base.rglob("*")):
                if item.is_file():
                    archive.write(item, item.relative_to(out).as_posix())
        refresh_installer(out, run)
    elif target == "linux":
        # NSH removes dashes from Unix binary names. Keep the portable app's
        # identity stable across upgrades, including user-level URI handoff.
        generated = base / "nekoterminal"
        desktop = base / "com.lazycat.neko.terminal.desktop"
        entry = desktop.read_text(encoding="utf-8")
        if generated.exists():
            if entry.splitlines().count("Exec=nekoterminal") != 1:
                raise SystemExit("Unexpected NSH desktop command")
            generated.replace(base / NAME)
            desktop.write_text(entry.replace("Exec=nekoterminal", f"Exec={NAME}"), encoding="utf-8")
        if not (base / NAME).is_file() or f"Exec={NAME}" not in desktop.read_text(encoding="utf-8").splitlines():
            raise SystemExit("Missing portable app or desktop command")
        with tarfile.open(base.with_suffix(".tar.gz"), "w:gz") as archive:
            archive.add(base, arcname=NAME)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--target", required=True, choices=("linux", "windows", "macos"))
    parser.add_argument("--target-dir", type=Path, default=ROOT / "target")
    options = parser.parse_args()
    package(options.out.resolve(), options.target_dir.resolve(), options.target,
            lambda *args: subprocess.run(args, check=True))
