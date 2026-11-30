#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Every source file starts with the SPDX identifier set as `license` in the
# workspace Cargo.toml: scripts/check-spdx.sh
# The frontend keeps the MIT notice of the template it derives from
# (frontend/LICENSE) and is not checked here; neither is the generated
# supply-chain/.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
license="$(sed -n 's/^license = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
test -n "$license" || { echo "no license in Cargo.toml" >&2; exit 2; }

# A failing git must fail the check, not pass it with no files.
tracked="$(git ls-files --cached --others --exclude-standard -- \
  '*.rs' '*.toml' '*.sh' '*.sql' '*.ps1' '*.plist' '*.service' \
  '.github/workflows/*.yml' 'Dockerfile' '.env.example')"

missing=0
while IFS= read -r file; do
  case "$file" in
    # cargo-vet rewrites supply-chain/ itself.
    frontend/*|supply-chain/*|*/Cargo.lock|Cargo.lock) continue ;;
  esac
  if ! head -n 5 "$file" | grep -q "SPDX-License-Identifier: $license\$"; then
    echo "missing or wrong SPDX header: $file" >&2
    missing=1
  fi
done <<< "$tracked"

if [ "$missing" -ne 0 ]; then
  echo "every file above needs: SPDX-License-Identifier: $license" >&2
  exit 1
fi
echo "SPDX headers OK ($license)"
