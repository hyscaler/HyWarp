#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Installs a Linux or macOS release archive the way docs/DEPLOYMENT.md
# describes and checks it works: scripts/smoke-test.sh <archive>
# Sets up with SQLite through the terminal wizard, runs the service, signs
# in, and stops it.
set -euo pipefail

bin=hywarp
archive="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
port="${SMOKE_PORT:-18080}"
work="$(mktemp -d)"
trap 'cd /; "$work/$bin/$bin" service stop >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
cd "$work"

tar -xzf "$archive"
cd "$bin"
test -x "$bin" && test -f LICENSE && test -f README.txt && test -f .env.example && test -f THIRD_PARTY.md

./$bin version | grep -q "^$bin "
password="smoke test password"
# Server: default address, the port, default URL, no proxy; then the
# default SQLite file; then the admin.
printf '\n%s\n\n\nsqlite\n\nSmoke\nsmoke@example.com\n%s\n%s\n\n' "$port" "$password" "$password" |
  ./$bin setup | grep -q 'Setup complete'
test "$(stat -c %a .env 2>/dev/null || stat -f %Lp .env)" = 600

./$bin service start | grep -q '^started (pid '
./$bin service status | grep -q '^running (pid '
base="http://127.0.0.1:$port"
curl -fsS "$base/healthz" | grep -q '"ok"'
curl -fsS "$base/readyz" | grep -q '"ready"'
curl -fsS "$base/" | grep -qi '<!doctype html>'
curl -fsS -H 'content-type: application/json' \
  -d "{\"email\":\"smoke@example.com\",\"password\":\"$password\"}" "$base/api/v1/auth/login" |
  grep -q '"role":"admin"'
./$bin service stop | grep -q '^stopped (pid '
status=0
./$bin service status > status.txt || status=$?
test "$status" -eq 3
grep -q 'stopped' status.txt
echo "smoke test passed: $(basename "$archive")"
