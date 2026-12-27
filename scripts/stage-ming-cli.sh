#!/usr/bin/env bash
# Optional for locally built LPKs. Pin the official Linux x86_64 musl asset;
# never install a PATH lookup, a user-supplied executable or a moving URL.
set -euo pipefail
archive=${1:?expected the ming-v0.1.44 Linux musl tarball}
content=${2:?expected the LPK content directory}
[[ -d $content && -f $archive ]]
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp -- "$archive" "$work/cli.tar.gz"
(
  cd "$work"
  echo 'a5cda93d7f930e8871754244957dd357df176fba37ed9eca372e410b88ed937b  cli.tar.gz' | sha256sum --strict --check
  tar -xOzf cli.tar.gz ./ming-cli > ming-cli
  echo 'c7a9affd414a0acb72c497100299994ab7fa6172f7bd724121d1d1343e0c12a8  ming-cli' | sha256sum --strict --check
)
install -m 0755 -T "$work/ming-cli" "$content/ming-cli"
