#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Builds one release archive (docs/DEPLOYMENT.md):
#   scripts/package.sh <target> <out-dir>
# Targets and where they build:
#   x86_64-unknown-linux-musl, aarch64-unknown-linux-musl
#       on Linux, cross-compiled with cargo-zigbuild (SQLite and ring are C)
#   x86_64-apple-darwin, aarch64-apple-darwin
#       on macOS with cargo and Xcode's compilers; needs GNU tar (gtar)
#   x86_64-pc-windows-msvc
#       on Windows with cargo and MSVC, run from Git Bash; needs Python for
#       the zip
# Needs frontend/dist (npm run build in frontend/); the binary refuses to
# build without it.
#
# The build is reproducible: same commit and toolchain, same bytes.
set -euo pipefail

target=${1:?target}
out=${2:?out-dir}
root="$(cd "$(dirname "$0")/.." && pwd)"
bin=hywarp

case "$target" in
  x86_64-unknown-linux-musl) os=linux arch=amd64 ext=tar.gz exe="" build=zigbuild ;;
  aarch64-unknown-linux-musl) os=linux arch=arm64 ext=tar.gz exe="" build=zigbuild ;;
  x86_64-apple-darwin) os=macos arch=amd64 ext=tar.gz exe="" build=build ;;
  aarch64-apple-darwin) os=macos arch=arm64 ext=tar.gz exe="" build=build ;;
  x86_64-pc-windows-msvc) os=windows arch=amd64 ext=zip exe=.exe build=build ;;
  *) echo "unsupported target: $target" >&2; exit 2 ;;
esac

test -f "$root/frontend/dist/index.html" || {
  echo "frontend/dist is missing: run npm ci && npm run build in frontend/" >&2
  exit 1
}

# Paths as the compiler sees them: Windows form under Git Bash.
native() {
  if command -v cygpath > /dev/null; then cygpath -w "$1"; else printf '%s' "$1"; fi
}

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)"
export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct)}"
export HYWARP_REQUIRE_FRONTEND=1
# Keep build machine paths out of the binary.
RUSTFLAGS="--remap-path-prefix=$(native "$root")=/$bin --remap-path-prefix=$(native "${CARGO_HOME:-$HOME/.cargo}")=/cargo"
case "$os" in
  # No link timestamp in the executable.
  windows) RUSTFLAGS="$RUSTFLAGS -C link-arg=/Brepro" ;;
  # The oldest macOS release that runs on Apple silicon.
  macos) export MACOSX_DEPLOYMENT_TARGET=11.0 ;;
esac
export RUSTFLAGS

cargo "$build" --manifest-path "$root/Cargo.toml" --release --locked -p "$bin" --target "$target"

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

mkdir -p "$out"
out="$(cd "$out" && pwd)"
archive="$out/${bin}_${version}_${os}_${arch}.$ext"
if [ "$ext" = zip ]; then
  # Only Windows archives are zips, and Python there is "python".
  python - "$(native "$stage")" "$bin" "$(native "$archive")" "$SOURCE_DATE_EPOCH" <<'EOF'
import os, sys, time, zipfile
stage, top, archive, epoch = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
stamp = time.gmtime(max(epoch, 315532800))[:6]
names = [top + "/"] + sorted(top + "/" + name for name in os.listdir(os.path.join(stage, top)))
with zipfile.ZipFile(archive, "w") as zf:
    for name in names:
        info = zipfile.ZipInfo(name, stamp)
        info.create_system = 3
        if name.endswith("/"):
            info.external_attr = (0o40755 << 16) | 0x10
            zf.writestr(info, b"")
            continue
        info.compress_type = zipfile.ZIP_DEFLATED
        info.external_attr = (0o100755 if name.endswith(".exe") else 0o100644) << 16
        with open(os.path.join(stage, name), "rb") as f:
            zf.writestr(info, f.read(), compresslevel=9)
EOF
else
  tar="$(command -v gtar || command -v tar)"
  "$tar" --version | grep -q 'GNU tar' || { echo "GNU tar is needed (gtar on macOS)" >&2; exit 1; }
  "$tar" --sort=name --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --numeric-owner \
    --format=gnu -C "$stage" -cf - "$bin" | gzip -9 -n > "$archive"
fi
echo "$archive"
