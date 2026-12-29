"""Verify the actual signed output, not just NSH's intermediate files."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
from zipfile import ZipFile


PACKAGE = "com.lazycat.neko.terminal"
LIB = "lib/arm64-v8a/libnsh.so"
FONT_FILES = [
    "preinstalled/HackNerdFontMono-Regular.ttf",
    "preinstalled/SymbolsNerdFontMono-Regular.ttf",
    "preinstalled/MapleMono-NF-CN-Regular.ttf",
    "licenses/Hack-LICENSE.txt",
    "licenses/NerdFontsSymbolsOnly-LICENSE.txt",
    "preinstalled/MapleMono-NF-CN-LICENSE.txt",
]


def require(condition, message):
    if not condition:
        raise SystemExit(f"APK verification failed: {message}")


def output(*command):
    return subprocess.check_output(command, text=True)


def check_signing(sdk, apk):
    subprocess.run([sdk / "zipalign", "-c", "-P", "16", "4", apk], check=True)
    certs = output(sdk / "apksigner", "verify", "--print-certs", apk)
    debug = subprocess.check_output([
        "keytool", "-exportcert", "-keystore", Path.home() / ".android/debug.keystore",
        "-alias", "androiddebugkey", "-storepass", "android",
    ])
    digests = re.findall(r"^Signer #\d+ certificate SHA-256 digest: (\w+)$", certs, re.M)
    require(digests == [hashlib.sha256(debug).hexdigest()], "not signed with the temporary debug key")


def check_manifest(sdk, apk):
    aapt = sdk / "aapt2"
    badging = output(aapt, "dump", "badging", apk)
    require(badging.startswith(f"package: name='{PACKAGE}' "), "wrong application ID")
    require(re.search(r"^(?:minSdkVersion|sdkVersion):'26'$", badging, re.M), "wrong minSdk")
    for entry in ["targetSdkVersion:'35'", "application-label:'neko-terminal'",
                  "application-label-zh-Hans:'小橘终端'", "native-code: 'arm64-v8a'"]:
        require(entry in badging.splitlines(), f"expected {entry}")
    require("application-icon-" in badging, "missing launcher icon")
    tree = output(aapt, "dump", "xmltree", apk, "--file", "AndroidManifest.xml")
    require(re.search(r":allowBackup\(0x[\da-f]+\)=false\b", tree), "allowBackup is not false")
    print(f"{PACKAGE}: 小橘终端, API 26 → 35, backup disabled")


def check_contents(apk, runtime):
    with ZipFile(apk) as archive:
        names = archive.namelist()
        require(len(names) == len(set(names)), "duplicate ZIP entries")
        libs = [path for path in names if path.endswith(".so")]
        require(libs == [LIB], f"unexpected native libraries: {libs}")
        for path in [LIB, "classes.dex", "assets/nsh/bundle.nshc", "assets/nsh/app.json"]:
            require(path in names and archive.getinfo(path).file_size > 0, f"missing or empty {path}")
        require(json.loads(archive.read("assets/nsh/app.json"))["id"] == PACKAGE, "wrong NSH app ID")
        sources = {LIB: runtime / LIB, "classes.dex": runtime / "classes.dex"}
        sources["assets/nsh/assets/@neko-terminal-native/themes/catalog.json"] = Path("../themes/catalog.json")
        for font in FONT_FILES:
            source = Path("../../src/frontend/public/fonts") / font
            sources[f"assets/nsh/assets/@neko-terminal-native/fonts/{source.name}"] = source
        icons = list(Path("../client/src/ui/icons/agents").glob("*.svg"))
        require(icons, "missing Agent icons in build input")
        for source in icons:
            sources[f"assets/nsh/assets/@neko-terminal-native/agents/{source.name}"] = source
        for path, source in sources.items():
            require(path in names, f"missing {path}")
            with archive.open(path) as packed, source.open("rb") as built:
                original = hashlib.file_digest(built, "sha256").digest()
                require(hashlib.file_digest(packed, "sha256").digest() == original, f"wrong {path}")
    print("Checked DEX, bundle, native library, shared themes, Agent icons, fonts and licenses")


def check_native(ndk_bin, runtime):
    # Same bytes as the packaged .so, verified by check_contents above.
    elf = output(ndk_bin / "llvm-readelf", "-hldnW", runtime / LIB)
    for pattern in [r"Class:\s+ELF64", r"Machine:\s+AArch64", r"Type:\s+DYN\b", r"\.note\.android\.ident"]:
        require(re.search(pattern, elf), f"not an Android arm64 shared object: missing {pattern}")
    loads = [line.split() for line in elf.splitlines() if line.strip().startswith("LOAD ")]
    require(loads and all(int(row[-1], 0) >= 16384 for row in loads), "incompatible ELF LOAD alignment")
    needed = re.findall(r"\(NEEDED\).*?\[(.*?)\]", elf)
    platform = ndk_bin.parent / "sysroot/usr/lib/aarch64-linux-android/26"
    require("libc.so" in needed and all("/" not in name and (platform / name).is_file() for name in needed),
            f"non-platform dependency: {needed}")
    symbols = output(ndk_bin / "llvm-nm", "--defined-only", runtime / "symbols/arm64-v8a/libnsh.so")
    require(re.search(r" [tT] ghostty_terminal_new$", symbols, re.M), "missing linked Ghostty VT")
    print(f"{LIB}: ELF64 AArch64, Ghostty VT linked, 16 KiB aligned; NEEDED: {', '.join(needed)}")


if __name__ == "__main__":
    require(len(sys.argv) == 5, "expected SDK tools, NDK bin, runtime and exactly one APK")
    sdk, ndk_bin, runtime, apk = map(Path, sys.argv[1:])
    require(apk.is_file(), f"missing {apk}")
    check_signing(sdk, apk)
    print("Temporary debug key and APK alignment verified")
    check_manifest(sdk, apk)
    check_contents(apk, runtime)
    check_native(ndk_bin, runtime)
    print(f"Verified {apk.name} ({apk.stat().st_size:,} bytes); no upload")
