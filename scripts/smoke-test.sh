#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Installs a release archive the way docs/DEPLOYMENT.md describes and checks
# it works:
#   scripts/smoke-test.sh <archive> [--boot]
# Linux and macOS take a .tar.gz; Windows takes the .zip and runs this under
# Git Bash. Starts the setup wizard as a service and checks it answers, then
# sets up with SQLite through the terminal wizard, runs the service, signs
# in, and stops it. With --boot it then installs the start at boot (systemd,
# launchd or a scheduled task, which needs root or an administrator), checks
# the server it starts, stops it and removes it again.
#
# SMOKE_DIR sets the folder to unpack in. For --boot on Linux it must not be
# under /tmp, which the systemd unit replaces with a private one.
set -euo pipefail

bin=hywarp
archive="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
boot="${2:-}"
port="${SMOKE_PORT:-18080}"
exe=""
case "$archive" in
  *.zip) exe=.exe ;;
esac
if [ -n "${SMOKE_DIR:-}" ]; then
  work="$(mktemp -d "$SMOKE_DIR/hywarp-smoke.XXXXXX")"
else
  work="$(mktemp -d)"
fi
uninstall=""
cleanup() {
  cd "$work/$bin" 2>/dev/null && [ -n "$uninstall" ] && $uninstall > /dev/null 2>&1
  cd /
  "$work/$bin/$bin$exe" service stop > /dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT
cd "$work"

if [ -n "$exe" ]; then unzip -q "$archive"; else tar -xzf "$archive"; fi
cd "$bin"
test -x "$bin$exe" && test -f LICENSE && test -f README.txt && test -f .env.example && test -f THIRD_PARTY.md

# Output goes to files: on Windows the server inherits the handles of
# whoever started it, so a pipe would stay open until the server stops.
run() {
  "./$bin$exe" "$@" > out.txt 2>&1 || { cat out.txt >&2; return 1; }
}
expect() {
  grep -q "$1" out.txt || { echo "expected $1 in:" >&2; cat out.txt >&2; exit 1; }
}

run version
expect "^$bin "
base="http://127.0.0.1:$port"

# Not set up yet: the service serves the setup wizard.
PORT="$port" run service start
expect '^started (pid '
expect 'Setup required'
curl -fsS "$base/healthz" | grep -q '"ok"'
curl -fsS "$base/api/v1/setup/status" | grep -q '"setup_required":true'
run service stop
expect '^stopped (pid '

password="smoke test password"
# Server: default address, the port, default URL, no proxy; then the
# default SQLite file; then the admin.
printf '\n%s\n\n\nsqlite\n\nSmoke\nsmoke@example.com\n%s\n%s\n\n' "$port" "$password" "$password" |
  run setup
expect 'Setup complete'
if [ -z "$exe" ]; then
  test "$(stat -c %a .env 2>/dev/null || stat -f %Lp .env)" = 600
fi

run service start
expect '^started (pid '
run service status
expect '^running (pid '
curl -fsS "$base/healthz" | grep -q '"ok"'
curl -fsS "$base/readyz" | grep -q '"ready"'
curl -fsS "$base/api/v1/setup/status" | grep -q '"setup_required":false'
curl -fsS "$base/" | grep -qi '<!doctype html>'
curl -fsS -H 'content-type: application/json' \
  -d "{\"email\":\"smoke@example.com\",\"password\":\"$password\"}" "$base/api/v1/auth/login" |
  grep -q '"role":"admin"'
run service stop
expect '^stopped (pid '
status=0
"./$bin$exe" service status > out.txt || status=$?
test "$status" -eq 3
expect 'not running'

if [ "$boot" = --boot ]; then
  case "$(uname -s)" in
    Linux) install="sudo ./install-systemd.sh" ;;
    Darwin) install="sudo ./install-launchd.sh" ;;
    *) install="powershell.exe -NoProfile -ExecutionPolicy Bypass -File install-task.ps1" ;;
  esac
  if [ -n "$exe" ]; then uninstall="$install -Uninstall"; else uninstall="$install --uninstall"; fi
  $install > out.txt 2>&1 || { cat out.txt >&2; exit 1; }
  for _ in $(seq 60); do
    curl -fsS "$base/healthz" > /dev/null 2>&1 && break
    sleep 1
  done
  curl -fsS "$base/healthz" | grep -q '"ok"' || {
    echo "the server started at boot does not answer; its log:" >&2
    cat logs/hywarp.log >&2 || true
    exit 1
  }
  run service status
  expect '^running (pid '
  # A stop through hywarp is a clean exit, which the system leaves stopped.
  run service stop
  expect '^stopped (pid '
  sleep 8
  status=0
  "./$bin$exe" service status > out.txt || status=$?
  test "$status" -eq 3 || { echo "the system restarted a server that was stopped" >&2; cat out.txt >&2; exit 1; }
  $uninstall > out.txt 2>&1 || { cat out.txt >&2; exit 1; }
  uninstall=""
fi
echo "smoke test passed: $(basename "$archive")"
