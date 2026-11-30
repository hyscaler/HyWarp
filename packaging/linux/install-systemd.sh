#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Installs HyWarp as a systemd service that starts at boot, for this folder
# and the user that owns it. Run it as root from the installation folder:
#
#   sudo ./install-systemd.sh              install, enable and start
#   sudo ./install-systemd.sh --uninstall  stop, disable and remove
#   ./install-systemd.sh --print           only print the unit
#
# Stop the background copy first (./hywarp service stop): systemd runs the
# server itself, in the foreground.
set -eu

home="$(cd "$(dirname "$0")" && pwd)"
user="$(stat -c %U "$home/hywarp")"
group="$(stat -c %G "$home/hywarp")"
unit="$(sed -e "s|@HOME@|$home|g" -e "s|@USER@|$user|g" -e "s|@GROUP@|$group|g" "$home/hywarp.service")"

if [ "${1:-}" = --print ]; then
  printf '%s\n' "$unit"
  exit 0
fi
[ "$(id -u)" = 0 ] || { echo "run it as root: sudo $0" >&2; exit 1; }
if [ "${1:-}" = --uninstall ]; then
  systemctl disable --now hywarp.service 2>/dev/null || true
  rm -f /etc/systemd/system/hywarp.service
  systemctl daemon-reload
  echo "hywarp.service is stopped and removed"
  exit 0
fi
[ "$user" != root ] || { echo "the folder must belong to an ordinary user, not root" >&2; exit 1; }
printf '%s\n' "$unit" > /etc/systemd/system/hywarp.service
systemctl daemon-reload
systemctl enable --now hywarp.service
echo "hywarp.service is enabled and started: systemctl status hywarp, journalctl -u hywarp"
