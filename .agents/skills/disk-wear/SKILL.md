---
name: disk-wear
description: Check SSD wear on this machine and every build server from SMART data, compare with the last readings, flag drives wearing fast or near their end, and record the readings in the private planning repository. Use when asked to check disk wear, SSD health or build server disks, on the daily scheduled check, or after heavy build work.
---

# Disk wear check

Rust builds write many gigabytes per run; coverage and mutation testing repeat that many times. SSDs wear out from writes, so builds run in RAM on build servers with plenty of memory (docs/TESTING.md, "Build in RAM"). This check confirms it is working: drives on the build servers and on this machine should barely move between readings.

## 1. Find the machines

Machine names are private: they never go into this repository, its commits or its issues.

- With a private planning repository (named in the git-ignored `AGENTS.local.md`, cloned under `repos/`): the build servers are in its `ENVIRONMENT.md`, "Build machines and runners", and past readings in its "Disk wear" section
- Without one: ask the user for the build servers' ssh names, and keep the readings in the git-ignored `AGENTS.local.md` under "Disk wear"

## 2. Read the drives

```sh
.agents/skills/disk-wear/disk-wear.sh --local <build server> <build server> ...
```

It reads every physical drive's SMART data (smartctl), here and over ssh (BatchMode, so an ssh that wants a password reports the host as unreachable instead of hanging). Columns: machine, device, model, percent of rated endurance used, terabytes written, available spare, media errors, power-on hours, verdict.

When a machine answers "install smartmontools" or "no SMART data", tell the user what that machine needs (smartmontools, and on Linux a sudoers rule letting the account run `smartctl` without a password). Never install anything or change sudoers yourself.

## 3. Compare with the last readings

For each drive, from the previous reading of the same machine and device:

- **Written per day** = (terabytes written now minus then) / days between. On a build server building in RAM this stays small; on a laptop or workstation it should be near what normal use writes
- **Percent used per month**, and the months left until 100% at that pace

Flag, in this order:

1. Any verdict other than `ok` (near rated endurance, spare running low, media errors)
2. A drive on pace to reach 100% used within 2 years
3. A machine writing more than 100 GB a day (a build server whose builds went to disk instead of RAM, or a laptop running full builds): name the likely cause and the fix (`eval "$(scripts/ram-target.sh)"`, or move the work to a build server)
4. A build server above 80% RAM use when checked, since builds there then wait or fall back to disk (check with `free -g` over ssh)

## 4. Record

Append one row per drive to the "Disk wear" table (planning `ENVIRONMENT.md`, or `AGENTS.local.md` without a planning repository): date, machine, device, percent used, TB written, spare, media errors, power-on hours, and a short note when something was flagged. Commit and push the planning repository (house trailer `Authored-By-Org: NetTantra Technologies`). The public repository is never touched.

## 5. Report

Tell the user in a few lines: the flagged drives first with the reason and the suggested action, then "the rest are fine" with the highest write rate seen. Keep machine names out of anything that could reach the public repository.

## Running it regularly

It is a daily scheduled task. When none is scheduled yet, offer once to schedule it, then do it only if the user agrees: a daily scheduled task in your agent that runs this skill (in Claude Code, the `schedule` skill), or, on a machine that should check itself, a cron entry such as `0 9 * * * cd <checkout> && .agents/skills/disk-wear/disk-wear.sh --local >> <private log>`; the comparison and recording still happen in the next session.
