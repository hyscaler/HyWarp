#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Installs HyWarp as a launchd daemon that starts at boot, for this folder
# and the user that owns it. Run it as root from the installation folder:
#
#   sudo ./install-launchd.sh              install and start
#   sudo ./install-launchd.sh --uninstall  stop and remove
#   ./install-launchd.sh --print           only print the property list
#
# Stop the background copy first (./hywarp service stop): launchd runs the
# server itself, in the foreground.
set -eu

label=com.hywarp.server
plist="/Library/LaunchDaemons/$label.plist"
home="$(cd "$(dirname "$0")" && pwd)"
user="$(stat -f %Su "$home/hywarp")"
group="$(stat -f %Sg "$home/hywarp")"
daemon="$(sed -e "s|@HOME@|$home|g" -e "s|@USER@|$user|g" -e "s|@GROUP@|$group|g" "$home/$label.plist")"

if [ "${1:-}" = --print ]; then
  printf '%s\n' "$daemon"
  exit 0
fi
[ "$(id -u)" = 0 ] || { echo "run it as root: sudo $0" >&2; exit 1; }
if [ "${1:-}" = --uninstall ]; then
  launchctl bootout "system/$label" 2>/dev/null || true
  rm -f "$plist"
  echo "$label is stopped and removed"
  exit 0
fi
[ "$user" != root ] || { echo "the folder must belong to an ordinary user, not root" >&2; exit 1; }
# The log belongs to the user, so `hywarp service start` can append to it
# later too.
sudo -u "$user" sh -c 'umask 077 && mkdir -p "$1/logs" && touch "$1/logs/hywarp.log"' sh "$home"
printf '%s\n' "$daemon" > "$plist"
chown root:wheel "$plist"
chmod 0644 "$plist"
launchctl bootout "system/$label" 2>/dev/null || true
launchctl bootstrap system "$plist"
echo "$label is installed and started: sudo launchctl print system/$label, ./hywarp service log"
