#!/usr/bin/env bash
set -euo pipefail
if [[ ${1:-} == --inspect ]]; then
    # No ioctl, network setup, selector lookup, credential or address output.
    python3 - <<'PY'
from pathlib import Path
import os
status = dict(line.split(':', 1) for line in Path('/proc/self/status').read_text().splitlines())
print('UID:', os.geteuid(), 'CAP_NET_ADMIN effective:', bool(int(status['CapEff'], 16) & (1 << 12)))
try:
    os.close(os.open('/dev/net/tun', os.O_RDWR | os.O_CLOEXEC))
    print('TUN device: openable (creation not attempted)')
except OSError as e:
    print('TUN device:', e.strerror)
PY
    exit
fi
: "${HUB_TEST:?path to the MingHub Rust test binary}" "${MING_CLI:?path to the ming-cli executable}"
MING_CLI="$(realpath "$MING_CLI")"
export MING_CLI
HUB_TEST="$(realpath "$HUB_TEST")"
test -x "$HUB_TEST"
test -x "$MING_CLI"
fixture=api::sdk::web::tests::sdk_web_live
unset PROBE_ISOLATED_PTY
if [[ ${1:-} == --pty && $# == 1 ]]; then
    : "${NEKO_TEST_PROVIDER:?path to the provider Rust test binary}" "${NEKO_TEST_AGENT:?path to the test agent}"
    NEKO_TEST_PROVIDER="$(realpath "$NEKO_TEST_PROVIDER")"
    NEKO_TEST_AGENT="$(realpath "$NEKO_TEST_AGENT")"
    test -x "$NEKO_TEST_PROVIDER"
    test -x "$NEKO_TEST_AGENT"
    export NEKO_TEST_PROVIDER NEKO_TEST_AGENT PROBE_ISOLATED_PTY=1
    fixture=api::sdk::web::tests::sdk_neko_live
elif [[ ${1:-} == --discovery && $# == 1 ]]; then
    fixture=api::sdk::web::tests::sdk_neko_live
elif (( $# )); then
    echo "usage: $0 [--inspect | --discovery | --pty]" >&2
    exit 2
fi
cd -- "$(dirname -- "$0")"
export CARGO_TARGET_DIR="$PWD/target"
features=()
if [[ $fixture == *sdk_neko_live ]]; then
    features=(--features discovery)
    tmp=$(mktemp -d)
    trap 'rm -rf -- "$tmp"' EXIT
    export PROBE_PEER_CLI="$tmp/peer-cli"
    cat > "$PROBE_PEER_CLI" <<'SH'
#!/usr/bin/env bash
set -eu
exec nsenter --net="/proc/$PROBE_PEER_PID/ns/net" "$MING_CLI" "$@"
SH
    chmod 700 "$PROBE_PEER_CLI"
fi
cargo test --locked "${features[@]}"
cargo build --locked "${features[@]}"
export SDK_WEB_EXAMPLE="$CARGO_TARGET_DIR/debug/neko-ming-probe"
unset MING_API_KEY MING_HUB
export PROBE_PARENT_NETNS
PROBE_PARENT_NETNS="$(readlink /proc/self/ns/net)"
unshare --user --map-root-user --net --pid --mount-proc --fork --kill-child bash -euo pipefail -c '
    ip link set lo up
    "$1" --list | grep -Fx "$2: test" >/dev/null
    if [[ $2 == *sdk_neko_live ]]; then
        unshare --net sleep 240 &
        export PROBE_PEER_PID=$!
        peer=/proc/$PROBE_PEER_PID/ns/net
        for _ in {1..100}; do
            if [[ -e $peer && ! $peer -ef /proc/self/ns/net ]]; then break; fi
            sleep 0.02
        done
        [[ -e $peer && ! $peer -ef /proc/self/ns/net ]]
        ip link add probe0 type veth peer name probe1
        ip link set probe1 netns "$PROBE_PEER_PID"
        ip addr add 192.0.2.1/30 dev probe0
        ip link set probe0 up
        nsenter --net="$peer" ip link set lo up
        nsenter --net="$peer" ip addr add 192.0.2.2/30 dev probe1
        nsenter --net="$peer" ip link set probe1 up
    fi
    # PID 1 exit tears down every process in both test namespaces.
    exec "$1" --exact "$2" --ignored --test-threads=1
' probe "$HUB_TEST" "$fixture"
