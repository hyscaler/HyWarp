#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Points cargo's build output at RAM. A Rust build writes many gigabytes,
# and repeated builds, coverage and mutation runs wear out SSDs, so build
# machines need plenty of RAM and build there (docs/TESTING.md):
#
#   eval "$(scripts/ram-target.sh)"     export CARGO_TARGET_DIR in /dev/shm
#   scripts/ram-target.sh clean         remove it when done
#
# Each working copy (and git worktree) gets its own folder, private to its
# user.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
key="$(printf '%s' "$root" | cksum | cut -d ' ' -f 1)"
dir="/dev/shm/hywarp-target-$key"

case "${1:-}" in
  clean) rm -rf "$dir"; exit 0 ;;
  "") ;;
  *) echo "usage: $0 [clean]" >&2; exit 2 ;;
esac

if [ ! -d /dev/shm ] || [ ! -w /dev/shm ]; then
  echo "no writable /dev/shm here: run builds on a build machine with enough RAM (docs/TESTING.md)" >&2
  exit 1
fi
mkdir -p -m 0700 "$dir"
echo "export CARGO_TARGET_DIR=$dir"
