#!/usr/bin/env bash
# Run from anywhere. All generated files, including the debug key, die with this build.
set -euo pipefail
umask 077
fail() { echo "Android verification: $*" >&2; exit 1; }
[[ $# == 0 || ( $# == 1 && $1 == --check ) ]] || fail 'usage: verify.sh [--check]'
[[ $(uname -sm) == 'Linux x86_64' ]] || fail 'requires Linux x86_64'

tools=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$tools/../../../.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/neko-arm64.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export CARGO_HOME=${CARGO_HOME:-$HOME/.cargo} RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
export HOME=$work/home NSH_HOME=$work/nsh NSH_RUNTIME=$work/runtime NSH_CACHE=$work/nsh-cache
export CARGO_TARGET_DIR=$work/target CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
export ZIG_GLOBAL_CACHE_DIR=$work/zig-global
unset NSH_KEYSTORE_PASSWORD GHOSTTY_VT_LIB_DIR GHOSTTY_VT_INCLUDE_DIR GHOSTTY_VT_PREBUILT_URL DOCS_RS ZIG
mkdir -p "$HOME" "$NSH_HOME" "$work/source/.cargo"

# Use a snapshot, not the invoking tree's Cargo config, locks or NSH build output.
shared_sources=(
    crates/program-status
    crates/hc-client
    src/herdr_socket_contract.json
    src/herdr/native_input.rs
    remoted/host/src/herdr/transport.rs
    remoted/host/src/hc/launch.rs
    remoted/host/src/hc/fixture.py
    src/plugins/file_transfer
    crates/plugin
    remoted/client/src/ui/icons/agents
    src/frontend/src/herdr-activity.ts
    src/frontend/src/herdr-agent-icons.ts
    src/plugins/ai_chat
    src/plugins/pomodoro
    src/plugins/terminal_diagnostics
    src/plugins/tinyasr
    src/plugins/white_noise
    src/plugins/zellij
    src/plugin/asr/model.rs
)
tar -C "$root" --exclude=target --exclude=.nsh --exclude=.cargo -cf - \
    remoted/{Cargo.toml,Cargo.lock,protocol,transport,direct,native,themes,client/src/ui/theme.json} \
    "${shared_sources[@]}" src/frontend/public/fonts | tar -C "$work/source" -xf -
cd "$work/source/remoted/native"
ext=ext/neko-terminal-native
python3 "$tools/inputs.py" "$ext/Cargo.lock" --prepare

ndk=${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to an installed NDK}
bin=$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin
target=aarch64-linux-android
export CC_aarch64_linux_android=$bin/aarch64-linux-android26-clang
export CXX_aarch64_linux_android=$bin/aarch64-linux-android26-clang++
export AR_aarch64_linux_android=$bin/llvm-ar
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
[[ -x $CC_aarch64_linux_android ]] || fail 'missing NDK API 26 clang'
[[ -d $(rustc --print target-libdir --target "$target") ]] || fail "missing Rust target $target"
[[ $(zig version) == 0.17.1 ]] || fail 'expected Zig 0.17.1'
if [[ $# == 0 ]]; then
    [[ $(nsh --version) == 'nsh 0.10.1 '* ]] || fail 'expected NSH CLI 0.10.1'
    # NSH chooses the newest installed build-tools. Give it only this pair,
    # without changing the installed SDK or invoking sdkmanager.
    installed=${ANDROID_HOME:-${ANDROID_SDK_ROOT:?Set ANDROID_HOME to the installed Android SDK}}
    export ANDROID_HOME=$work/sdk ANDROID_SDK_ROOT=$work/sdk
    mkdir -p "$ANDROID_HOME/platforms" "$ANDROID_HOME/build-tools"
    ln -s "$installed/platforms/android-35" "$ANDROID_HOME/platforms/"
    ln -s "$installed/build-tools/36.0.0" "$ANDROID_HOME/build-tools/"
    android_jar=$ANDROID_HOME/platforms/android-35/android.jar
    [[ -f $android_jar ]] || fail 'missing Android SDK platform 35'
    sdk=$ANDROID_HOME/build-tools/36.0.0
    for tool in aapt2 apksigner d8 zipalign; do
        [[ -x $sdk/$tool ]] || fail "missing $sdk/$tool"
    done
    javac -version
fi

# Only accept pinned sources. NEKO_ANDROID_ARCHIVES is an optional read-only cache.
extract() {
    local url=$1 digest=$2 dest=$3 name=${1##*/}
    local archive=$work/$name
    if [[ -n ${NEKO_ANDROID_ARCHIVES:-} && -f $NEKO_ANDROID_ARCHIVES/$name ]]; then
        cp "$NEKO_ANDROID_ARCHIVES/$name" "$archive"
    else
        curl -fsSL --retry 3 --proto '=https' -o "$archive" "$url"
    fi
    echo "$digest  $archive" | sha256sum -c -
    mkdir -p "$dest"
    tar -xzf "$archive" --strip-components=1 -C "$dest"
}

# Keep the normal build.rs for NSH's host descriptor. Only Android uses the
# target-specific Cargo `links` override and its own, NDK-built archive.
export GHOSTTY_SOURCE_DIR=$work/ghostty GHOSTTY_ZIG_SYSTEM_DIR=$work/deps
release=https://release.files.ghostty.org/libghostty-vt/1.0.1/libghostty-vt-1.0.1
extract "$release.tar.gz" 333dfce97641ef9b536bb9e08907ad86abaaada50e8f7417b70d9284adef37aa "$GHOSTTY_SOURCE_DIR"
extract "$release-deps.tar.gz" 91a4e10960a52bf5bf4b15aa2a2cddaff8a89d6cd903d3055bda4fd17de3356d "$GHOSTTY_ZIG_SYSTEM_DIR"
(
    cd "$GHOSTTY_SOURCE_DIR"
    zig build -Demit-lib-vt -Doptimize=ReleaseFast -Dsimd=true \
        -Dtarget="$target.26" -Dcpu=baseline -Dversion-string=1.0.1 \
        -Dlib-version-string=1.0.1 -Demit-xcframework=false -Demit-themes=false \
        --prefix "$work/arm64" --cache-dir "$work/zig-cache" --system "$GHOSTTY_ZIG_SYSTEM_DIR" \
        -j"${CARGO_BUILD_JOBS:-3}"
)
# Require *every* object to link against API 26 Bionic, even in --check mode.
"$CC_aarch64_linux_android" -shared -Wl,-z,defs -Wl,--whole-archive \
    "$work/arm64/lib/libghostty-vt.a" -Wl,--no-whole-archive -lm -o "$work/probe.so"
echo "Ghostty VT 1.0.1: API 26 $target whole-archive link passed"
cat > "$work/source/.cargo/config.toml" <<TOML
[target.aarch64-linux-android.ghostty-vt]
rustc-link-lib = ["static=ghostty-vt"]
rustc-link-search = ["native=$work/arm64/lib"]
rustc-env = { GHOSTTY_VT_COMMIT = "108cacb17ed8990840cd14abfce43d8ed8503ca1", GHOSTTY_VT_VERSION = "1.0.1" }
commit = "108cacb17ed8990840cd14abfce43d8ed8503ca1"
version = "1.0.1"
build_metadata = "ghostty-vt.1.0.1"
include = "$work/arm64/include"
TOML
cargo check --locked --manifest-path "$ext/Cargo.toml" --target "$target" --lib
if [[ ${1:-} == --check ]]; then exit 0; fi

# The NSH runtime supplies only Java here. No prebuilt libnsh.so can stand in
# for the application's Rust modules. Match NSH 0.10.1's dex-only build.
extract https://static.crates.io/crates/nsh-platform-android/nsh-platform-android-0.10.1.crate \
    49c6143737132c99805cc049fef8edfc03495e2fe80c755a1aee72e78da46878 "$work/platform"
dex=$NSH_RUNTIME/android/release
mkdir -p "$work/classes" "$dex"
mapfile -d '' java_files < <(find "$work/platform/java" -name '*.java' -print0)
javac --release 17 -Xlint:-options -encoding UTF-8 -classpath "$android_jar" -d "$work/classes" "${java_files[@]}"
jar cf "$work/classes.jar" -C "$work/classes" .
"$sdk/d8" --min-api 26 --lib "$android_jar" --output "$dex" "$work/classes.jar"

# nsh-icon accepts nsh-core >=0.7. Seed the disposable generated workspace
# from the extension's lock to avoid resolving a second, incompatible core.
generated=.nsh/rust-describe
mkdir -p "$generated"
cp "$ext/Cargo.lock" "$generated/Cargo.lock"
cp nsh.lock "$work/nsh.lock"
export CARGO_PROFILE_RUNNER_LTO=off CARGO_PROFILE_RUNNER_CODEGEN_UNITS=16 CARGO_PROFILE_RUNNER_OPT_LEVEL=0
nsh package --target android --abi arm64-v8a --format apk --out "$work/out" -v
cmp -s nsh.lock "$work/nsh.lock" || fail 'nsh package changed the module lock'
python3 "$tools/inputs.py" "$generated/Cargo.lock"
python3 "$tools/check_apk.py" "$sdk" "$bin" "$generated/android-release" "$work/out"/*.apk
