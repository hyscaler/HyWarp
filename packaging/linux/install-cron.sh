#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Starts HyWarp at boot from the crontab of the user that owns this folder,
# for a server where you have no root for install-systemd.sh. Run it as
# that user, not root, from the installation folder:
#
#   ./install-cron.sh              add the @reboot line and start the server
#   ./install-cron.sh --uninstall  remove the line (the server keeps running)
#   ./install-cron.sh --print      only print the line
#
# cron starts the server once at boot with `hywarp service start`. Unlike
# systemd it does not restart a server that fails, and the log is
# logs/hywarp.log (./hywarp service log).
set -eu

home="$(cd "$(dirname "$0")" && pwd)"
line="@reboot \"$home/hywarp\" service start >/dev/null 2>&1"

if [ "${1:-}" = --print ]; then
  printf '%s\n' "$line"
  exit 0
fi
[ "$(id -u)" != 0 ] || { echo "run it as the user that owns this folder, not root" >&2; exit 1; }
command -v crontab >/dev/null || { echo "crontab is not installed" >&2; exit 1; }

# The crontab without this folder's line; empty when there is no crontab.
others="$(crontab -l 2>/dev/null | grep -vF "\"$home/hywarp\" service start" || true)"

if [ "${1:-}" = --uninstall ]; then
  printf '%s\n' "$others" | sed '/./,$!d' | crontab -
  echo "the @reboot line is removed; stop the server with ./hywarp service stop"
  exit 0
fi
{ [ -z "$others" ] || printf '%s\n' "$others"; printf '%s\n' "$line"; } | crontab -
"$home/hywarp" service status >/dev/null 2>&1 || "$home/hywarp" service start
echo "HyWarp starts at boot from this user's crontab: crontab -l, ./hywarp service log"
