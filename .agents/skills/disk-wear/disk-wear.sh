#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Reads SSD wear from SMART data, on this machine and over ssh on others:
#
#   disk-wear.sh                 this machine
#   disk-wear.sh host1 host2     each host over ssh (BatchMode; no prompts)
#   disk-wear.sh --local host1   this machine and the hosts
#
# Prints one tab-separated line per drive: machine, device, model, percent
# used, terabytes written, available spare percent, media errors, power-on
# hours, and a verdict (ok, or what to look at). Needs smartctl
# (smartmontools) on each machine, and python3 here. On Linux, smartctl
# usually needs root: it runs `sudo -n smartctl` when the plain run cannot
# read the drive, so give the account a sudoers rule for smartctl only.
set -euo pipefail

# Runs on each machine; prints "device<TAB>smartctl JSON" per drive.
probe='
set -u
if [ "$(uname)" = Darwin ]; then
  devices=$(diskutil list internal physical | awk "/^\/dev\/disk/ {print \$1}")
else
  devices=$(lsblk -dno NAME,TYPE 2>/dev/null | awk "\$2 == \"disk\" {print \"/dev/\" \$1}")
fi
command -v smartctl >/dev/null 2>&1 || { printf "%s\tNO_SMARTCTL\n" "-"; exit 0; }
for device in $devices; do
  out=$(smartctl -j -a "$device" 2>/dev/null || true)
  case "$out" in
    *smart_health_information_log*|*ata_smart_attributes*) ;;
    *) out=$(sudo -n smartctl -j -a "$device" 2>/dev/null || true) ;;
  esac
  printf "%s\t%s\n" "$device" "$(printf %s "$out" | tr -d "\n\t")"
done
'

local=0
hosts=()
for arg in "$@"; do
  case "$arg" in
    --local) local=1 ;;
    -h|--help) sed -n '3,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) hosts+=("$arg") ;;
  esac
done
[ ${#hosts[@]} -gt 0 ] || local=1

readings() {
  if [ "$1" = local ]; then
    bash -c "$probe"
  else
    ssh -o BatchMode=yes -o ConnectTimeout=10 "$1" bash -s <<<"$probe" ||
      printf '%s\tUNREACHABLE\n' "-"
  fi
}

{
  [ "$local" = 0 ] || readings local | sed "s/^/$(hostname -s)\t/"
  for host in "${hosts[@]+"${hosts[@]}"}"; do
    readings "$host" | sed "s/^/$host\t/"
  done
} | python3 -I -c '
import json, sys

print("machine\tdevice\tmodel\tused_pct\ttb_written\tspare_pct\tmedia_errors\tpower_on_hours\tverdict")
for line in sys.stdin:
    machine, device, raw = (line.rstrip("\n").split("\t", 2) + ["", ""])[:3]
    if raw in ("NO_SMARTCTL", "UNREACHABLE", ""):
        verdict = {"NO_SMARTCTL": "install smartmontools", "UNREACHABLE": "cannot reach over ssh"}.get(raw, "no SMART data (needs sudo for smartctl?)")
        print(f"{machine}\t{device}\t-\t-\t-\t-\t-\t-\t{verdict}")
        continue
    try:
        data = json.loads(raw)
    except ValueError:
        print(f"{machine}\t{device}\t-\t-\t-\t-\t-\t-\tunreadable SMART output")
        continue
    model = data.get("model_name", "-")
    hours = data.get("power_on_time", {}).get("hours", "-")
    used = spare = errors = written = None
    nvme = data.get("nvme_smart_health_information_log")
    if nvme:
        used = nvme.get("percentage_used")
        spare = nvme.get("available_spare")
        threshold = nvme.get("available_spare_threshold", 10)
        errors = nvme.get("media_errors")
        units = nvme.get("data_units_written")
        written = units * 512000 / 1e12 if units is not None else None
    else:
        threshold = 10
        attrs = {a.get("id"): a for a in data.get("ata_smart_attributes", {}).get("table", [])}
        for wear_id in (177, 231, 233, 202):  # wear leveling, life left, wearout, percent life remaining
            if wear_id in attrs:
                used = 100 - attrs[wear_id].get("value", 100)
                break
        if 5 in attrs:
            errors = attrs[5].get("raw", {}).get("value")
        if 241 in attrs:
            lbas = attrs[241].get("raw", {}).get("value", 0)
            written = lbas * data.get("logical_block_size", 512) / 1e12
        if data.get("rotation_rate", 0):
            used = None  # a spinning disk: no flash to wear
    problems = []
    if used is not None and used >= 80:
        problems.append("near its rated endurance")
    if spare is not None and (spare <= threshold or spare < 20):
        problems.append("spare blocks running low")
    if errors:
        problems.append("media errors")
    show = lambda v, f="{}": "-" if v is None else f.format(v)
    print("\t".join([machine, device, model, show(used), show(written, "{:.1f}"), show(spare),
                     show(errors), show(hours), ", ".join(problems) or "ok"]))
'
