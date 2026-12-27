#!/usr/bin/env bash
# Pin the official Linux x86_64 musl asset for online and offline builds;
# never install a PATH lookup, a user-supplied executable or a moving URL.
set -euo pipefail
archive=${1-}
content=${2:?expected the LPK content directory}
[[ -d $content ]]
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
if [[ -n $archive ]]; then
  [[ -f $archive ]]
  cp -- "$archive" "$work/cli.tar.gz"
else
  curl --fail --location --proto '=https' --proto-redir '=https' --retry 3 \
    --connect-timeout 15 --max-time 1200 --retry-max-time 1200 --output "$work/cli.tar.gz" \
    'https://github.com/ca-x/minghub-web/releases/download/ming-v0.1.44/ming-cli-x86_64-unknown-linux-musl.tar.gz'
fi
(
  cd "$work"
  echo 'a5cda93d7f930e8871754244957dd357df176fba37ed9eca372e410b88ed937b  cli.tar.gz' | sha256sum --strict --check
  tar -xOzf cli.tar.gz ./ming-cli > ming-cli
  echo 'c7a9affd414a0acb72c497100299994ab7fa6172f7bd724121d1d1343e0c12a8  ming-cli' | sha256sum --strict --check
)
install -m 0755 -T "$work/ming-cli" "$content/ming-cli"
