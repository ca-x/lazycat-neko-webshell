#!/usr/bin/env bash
# Run only locally built, trusted binaries. No host registration or network changes.
set -euo pipefail
: "${MING_NATIVE_TEST:?path to the ming-plugins Rust test binary}"
: "${MING_ADAPTER:?path to the matching pinned ming-neko-terminal executable}"
cd -- "$(dirname -- "$0")"
receiver=${NEKO_RECEIVER:-../../remoted/native/ext/neko-terminal-native/target/debug/examples/check_handoff}
[[ -x "$MING_NATIVE_TEST" && -f "$MING_ADAPTER" && -x "$receiver" ]]
umask 022
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
mkdir -p "$root"/{home/.config,usr/{bin,share/applications},sys/class/net/neko0,dev,proc,tmp,etc}
install -m 755 "$MING_NATIVE_TEST" "$root/usr/bin/ming"
install -m 755 "$receiver" "$root/usr/bin/neko-terminal"
install -m 755 "$MING_ADAPTER" "$root/usr/bin/ming-neko-terminal"
strip "$root/usr/bin/neko-terminal" "$root/usr/bin/ming"
for binary in "$root"/usr/bin/*; do
    ldd "$binary" | awk '/=> \//{print $3} $1~/^\// {print $1}' | while read -r lib; do
        cp -L --parents -- "$lib" "$root"
    done
done
app=com.lazycat.neko.terminal.desktop
cat > "$root/usr/share/applications/$app" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Neko Terminal
Exec=/usr/bin/neko-terminal %u
MimeType=x-scheme-handler/neoko-terminal;
X-Neko-Terminal-Version=1
DESKTOP
printf '[Default Applications]\nx-scheme-handler/neoko-terminal=%s;\n' "$app" > "$root/home/.config/mimeapps.list"
printf '[MIME Cache]\nx-scheme-handler/neoko-terminal=%s;\n' "$app" > "$root/usr/share/applications/mimeinfo.cache"
unshare --user --map-root-user --net --pid --mount-proc --fork --kill-child bash -euo pipefail -s -- "$root" <<'TEST'
ip link set lo up
ip tuntap add dev neko0 mode tun
ip addr add 10.77.1.2/24 dev neko0
ip link set neko0 up
# The user namespace cannot remount sysfs here. Mirror just these two flags
# after checking the actual TUN using netlink. Addresses come from the kernel.
ip -j -d link show neko0 | jq -e '.[0] | .linkinfo.info_data.type=="tun" and (.flags|index("UP")!=null)' >/dev/null
printf '0x1001\n' > "$1/sys/class/net/neko0/tun_flags"
printf '0x1091\n' > "$1/sys/class/net/neko0/flags"
mount --bind /proc "$1/proc"
touch "$1/dev/null"; mount --bind /dev/null "$1/dev/null"
root=$1
sender=/usr/bin/ming
fixture() {
    env -i MING_NEKO_FIXTURE=isolated MING_NEKO_PORTABLE="${portable:-0}" HOME=/home \
        LANG=C.UTF-8 XDG_DATA_DIRS=/usr/share GIO_USE_VFS=local \
        PATH=/usr/bin:/usr/sbin LD_LIBRARY_PATH=/usr/lib chroot "$root" "$@"
}
run() {
    rm -f "$root"/tmp/neko-handoff-{passed,rejected}
    fixture "$sender" \
        --exact terminal::tests::isolated_neko_handoff --ignored --nocapture
}
no_handler() {
    if run >"$root/result" 2>&1; then
        echo "Unsafe handler accepted: $1" >&2
        exit 1
    fi
    # The trusted test asserts verified=true on its first handler probe.
    grep -q 'left: Null' "$root/result" || { cat "$root/result" >&2; exit 1; }
    [[ ! -e "$root/tmp/neko-handoff-passed" && ! -e "$root/tmp/neko-handoff-rejected" ]]
    echo "Ming: refused $1"
}
ack() {
    for i in {1..100}; do
        if [[ -f "$root/tmp/neko-handoff-$1" ]]; then return 0; fi
        sleep 0.02
    done
    echo "Missing receiver acknowledgement: $1" >&2
    exit 1
}

# A user-local desktop is discoverable but requires confirmation.
mkdir -p "$root/home/.local/share"
cp -r "$root/usr/share/applications" "$root/home/.local/share/"
no_handler 'unconfirmed user-local handler'
rm -r "$root/home/.local/share/applications"
chmod 775 "$root/usr/bin/neko-terminal"
no_handler 'group-writable Neko binary'
chmod 755 "$root/usr/bin/neko-terminal"
printf '0x1002\n' > "$root/sys/class/net/neko0/tun_flags"
no_handler 'TAP instead of TUN'
printf '0x1001\n' > "$root/sys/class/net/neko0/tun_flags"

# The receiver must refuse untrusted Ming. It may close before the sender
# commits, so check the receiver's own result, not the sender's exit code.
chmod 775 "$root/usr/bin/ming"
run >"$root/result" 2>&1 || :
ack rejected
chmod 755 "$root/usr/bin/ming"
echo 'Neko: refused group-writable Ming binary'

# A /16 is not the published /24 even though the local IP is identical.
ip addr del 10.77.1.2/24 dev neko0
ip addr add 10.77.1.2/16 dev neko0
run >"$root/result" 2>&1 || { cat "$root/result" >&2; exit 1; }
ack rejected
ip addr del 10.77.1.2/16 dev neko0
ip addr add 10.77.1.2/24 dev neko0
echo 'Neko: refused a changed mesh prefix'

run
ack passed
echo 'Ming → Neko: verified one descriptor; repeat commit and repeat receive rejected.'

# Register a real portable Desktop Entry via the production settings bridge.
receiver='/home/小橘 绿色版/neko-terminal'
mkdir -p "$root/${receiver%/*}/nsh"
mv "$root/usr/bin/neko-terminal" "$root$receiver"
printf '{}\n' > "$root/${receiver%/*}/nsh/app.json"
printf 'fixture' > "$root/${receiver%/*}/nsh/bundle.nshc"
fixture "$receiver" --register-fixture
no_handler 'unconfirmed portable Neko'
portable=1
run
ack passed
echo 'Ming plugin → portable Neko: confirmed, changed and revoked identities checked.'

sender='/home/鸣台 绿色版/ming'
mkdir -p "$root/${sender%/*}/nsh"
mv "$root/usr/bin/ming" "$root$sender"
printf '{}\n' > "$root/${sender%/*}/nsh/app.json"
printf 'fixture' > "$root/${sender%/*}/nsh/bundle.nshc"
cat > "$root/home/.local/share/applications/app.minghub.ming.portable.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Ming
Exec="$sender" %u
MimeType=x-scheme-handler/ming;
DESKTOP
sed -i '/^\[Default Applications\]$/a x-scheme-handler/ming=app.minghub.ming.portable.desktop;' "$root/home/.config/mimeapps.list"
run >"$root/result" 2>&1 || :
ack rejected
fixture "$receiver" --confirm-fixture
run
ack passed
echo 'Portable Ming → portable Neko: refused before confirmation, then received once.'
printf 'changed' > "$root/${sender%/*}/nsh/bundle.nshc"
run >"$root/result" 2>&1 || :
ack rejected
echo 'Neko: refused a changed Ming bundle.'
TEST
