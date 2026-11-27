#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Builds one release archive (docs/DEPLOYMENT.md):
#   scripts/package.sh <target> <out-dir>
# Targets:
#   x86_64-unknown-linux-musl, aarch64-unknown-linux-musl
# Every target is cross-compiled with cargo-zigbuild (SQLite and ring are C),
# so one Linux machine builds them all. Needs frontend/dist (npm run build
# in frontend/); the binary refuses to build without it.
#
# The build is reproducible: same commit and toolchain, same bytes.
set -euo pipefail

target=${1:?target}
out=${2:?out-dir}
root="$(cd "$(dirname "$0")/.." && pwd)"
bin=hywarp

case "$target" in
  x86_64-unknown-linux-musl) os=linux arch=amd64 ext=tar.gz exe="" ;;
  aarch64-unknown-linux-musl) os=linux arch=arm64 ext=tar.gz exe="" ;;
  *) echo "unsupported target: $target" >&2; exit 2 ;;
esac

test -f "$root/frontend/dist/index.html" || {
  echo "frontend/dist is missing: run npm ci && npm run build in frontend/" >&2
  exit 1
}

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)"
export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct)}"
export HYWARP_REQUIRE_FRONTEND=1
# Keep build machine paths out of the binary.
export RUSTFLAGS="--remap-path-prefix=$root=/$bin --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"

cargo zigbuild --manifest-path "$root/Cargo.toml" --release --locked -p "$bin" --target "$target"

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir -m 0755 "$stage/$bin"
install -m 0755 "${CARGO_TARGET_DIR:-$root/target}/$target/release/$bin$exe" "$stage/$bin/$bin$exe"
install -m 0644 "$root/LICENSE" "$root/THIRD_PARTY.md" "$root/packaging/README.txt" "$root/.env.example" "$stage/$bin/"
# The files that start the server at boot on this system.
for file in "$root/packaging/$os"/*; do
  mode=0644
  [ -x "$file" ] && mode=0755
  install -m "$mode" "$file" "$stage/$bin/"
done
find "$stage" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +

mkdir -p "$out"
out="$(cd "$out" && pwd)"
archive="$out/${bin}_${version}_${os}_${arch}.$ext"
if [ "$ext" = zip ]; then
  rm -f "$archive"
  (cd "$stage" && find "$bin" | LC_ALL=C sort | TZ=UTC zip -X -q -@ "$archive")
else
  tar --sort=name --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --numeric-owner \
    --format=gnu -C "$stage" -cf - "$bin" | gzip -9 -n > "$archive"
fi
echo "$archive"
