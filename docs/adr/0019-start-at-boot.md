# 0019: Start at boot on Linux, macOS and Windows

- Status: Accepted
- Date: 2026-11-30

## Context

The first release ships archives for Linux, macOS and Windows. `hywarp service start` runs a background copy, but nothing starts it again after a reboot, and ADR 0002 leaves the boot to each system's own tool. Each archive therefore needs a small, readable way to hand the server to that tool, and `hywarp service status|log|stop` should keep working on the server it starts.

## Decision

- **The system runs `hywarp start` in the foreground**, as the user that owns the installation folder, on every system. The lock, the pid file and the stop file (ADR 0002) work the same whoever started the process, so `service status` and `service stop` see it. A stop through `hywarp service stop` exits with code 0, and each system is told to restart only after a failure, so a stopped server stays stopped until the next boot
- **Linux: a systemd unit**, `hywarp.service`, written by `install-systemd.sh` with the folder's path and owner. It confines the server to its folder and the network, and its log is the journal
- **macOS: a launchd daemon** in `/Library/LaunchDaemons`, `com.hywarp.server.plist`, written by `install-launchd.sh` with `UserName` set to the folder's owner. A daemon starts at boot without anyone signed in; a launch agent would start only at sign-in. `KeepAlive` with `SuccessfulExit` false restarts it after a failure only. Its output goes to `logs/hywarp.log`, created by the user first, so `service log` works and the file stays the user's
- **Windows: a scheduled task**, `HyWarp`, registered by `install-task.ps1` to run at startup as the user who runs the script, with an S4U logon (no stored password, no sign-in needed) and without elevation. A Windows service would need the binary to answer the Service Control Manager, which takes either `unsafe` calls, forbidden here (ADR 0005), or a new dependency; a plain executable registered with `sc.exe` never reports that it started, so the manager counts the start as failed. The task runs `cmd.exe` only to append the server's output to `logs\hywarp.log`, since Task Scheduler drops it. The script also limits the folder's access list to that user, SYSTEM and Administrators, as Windows has no file modes to protect `.env`
- **One script per system, in the archive.** Each takes the folder from its own location and supports printing what it would install and removing it again (`--print`, `--uninstall`; `-Print`, `-Uninstall`)
- **CI runs each of them.** The smoke test with `--boot` installs the start at boot on a Linux, a macOS and a Windows runner, checks the server answers and that `service status` and `service stop` work on it, and removes it

## Consequences

- CI does not reboot: it checks that the system starts the server when the start at boot is installed. On Windows `Start-ScheduledTask` runs the task once, so the startup trigger itself is not exercised
- On Windows the server is not visible in the Services list; `Get-ScheduledTask HyWarp` and `hywarp.exe service status` show it
- The S4U logon has no network credentials, so the server cannot open files on network shares under its user; local files and TCP connections, including to a database server, work
- On Windows a server started by `service start` inherits the handles of whoever started it, so a pipe capturing that command's output stays open until the server stops; CI and the tests redirect it to files. Rust's `CommandExt::inherit_handles`, in a later release, could end that once the server opens its own log file
