#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Throwaway database servers for the test suite (docs/TESTING.md):
#   eval "$(scripts/test-db.sh up)"   start them and export their URLs
#   scripts/test-db.sh down           remove them
# The tests create one database per test inside each, so runs never collide.
# SQLite needs no server and is always tested. Each server keeps its data
# in RAM (tmpfs, capped by HYWARP_TEST_DB_RAM, default 48g), so test runs
# never write to the disk and cannot take all of the host's memory. Tests
# drop the test databases older than 30 minutes when they start; `down` then
# `up` frees everything at once.
set -euo pipefail

prefix="${HYWARP_TEST_DB_PREFIX:-hywarp-test}"

# start NAME IMAGE PORT INNER_PORT DATA_DIR READY_COMMAND ENV...
start() {
  local name="$prefix-$1" image="$2" port="$3" inner="$4" data="$5" ready="$6"
  shift 6
  if ! docker inspect "$name" >/dev/null 2>&1; then
    local env=()
    for pair in "$@"; do env+=(-e "$pair"); done
    docker run -d --name "$name" -p "127.0.0.1:${port}:${inner}" --tmpfs "$data:size=${HYWARP_TEST_DB_RAM:-48g}" --shm-size 1g "${env[@]}" "$image" >/dev/null
  elif [ "$(docker inspect -f '{{.State.Running}}' "$name")" != true ]; then
    docker start "$name" >/dev/null
  fi
  for _ in $(seq 1 90); do
    if docker exec "$name" sh -c "$ready" >/dev/null 2>&1; then return 0; fi
    sleep 1
  done
  echo "$name did not become ready" >&2
  exit 1
}

case "${1:-}" in
  up)
    start postgres postgres:17-alpine "${HYWARP_TEST_PG_PORT:-55432}" 5432 /var/lib/postgresql/data 'pg_isready -U hywarp' \
      POSTGRES_USER=hywarp POSTGRES_PASSWORD=test-only
    echo "export HYWARP_TEST_POSTGRES_URL=postgres://hywarp:test-only@127.0.0.1:${HYWARP_TEST_PG_PORT:-55432}/postgres"
    ;;
  down)
    for engine in postgres mysql mariadb; do
      docker rm -f "$prefix-$engine" >/dev/null 2>&1 || true
    done
    ;;
  *)
    echo "usage: $0 up|down" >&2
    exit 2
    ;;
esac
