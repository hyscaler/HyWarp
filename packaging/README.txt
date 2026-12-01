HyWarp

This folder is the whole installation: the hywarp binary (hywarp.exe on
Windows), and the files it creates next to it (.env, data/, logs/, run/).
Run it as an ordinary user; it refuses to run as root.

Quick start

  ./hywarp service start         Linux and macOS
  .\hywarp.exe service start     Windows

With no configuration the server starts the setup wizard and prints a
one-time access secret. Open the address it prints, enter the secret, and
answer the questions. Or set up in the terminal instead:

  ./hywarp setup
  ./hywarp service start

Commands

  hywarp start                     run in the foreground (the default)
  hywarp service start|stop|restart
  hywarp service status            exits with 3 when not running
  hywarp service log [-n 50] [-f]
  hywarp config check              check .env without starting
  hywarp migrate                   apply database migrations
  hywarp admin reset-password EMAIL [--disable-totp]
  hywarp version

Configuration lives in .env (mode 0600), which the wizard writes;
.env.example lists every setting. Environment variables override it, and
HYWARP_HOME moves the installation folder.

Unsigned binaries

The macOS and Windows binaries are not signed.

  macOS: an archive downloaded with a browser is quarantined, and macOS
  then refuses to run the binary ("cannot be opened because the developer
  cannot be verified", or "Apple could not verify ... is free of malware").
  Remove the flag once, in this folder:

    xattr -dr com.apple.quarantine .

  A download with curl is not quarantined.

  Windows: SmartScreen may show "Windows protected your PC" on the first
  run. Choose "More info", then "Run anyway". Or unblock the zip before
  you unpack it: Unblock-File hywarp_*_windows_amd64.zip

Start at boot

Stop the background copy first (hywarp service stop): the system then runs
the server itself, in the foreground, as the user that owns this folder.

  Linux (systemd):  sudo ./install-systemd.sh
                    logs: journalctl -u hywarp
  Linux (cron, no root): ./install-cron.sh
                    logs: ./hywarp service log
  macOS (launchd):  sudo ./install-launchd.sh
                    logs: ./hywarp service log
  Windows (Task Scheduler), from an elevated PowerShell in this folder:
                    powershell -ExecutionPolicy Bypass -File .\install-task.ps1
                    logs: .\hywarp.exe service log

hywarp service status and hywarp service stop work on that server too; a
server stopped that way stays stopped until the next boot. Each script
takes --uninstall (-Uninstall on Windows) to remove the start at boot.

To upgrade, stop the server, replace the binary, and start it again.
Migrations run on start. Back up .env and the database first.

Third-party notices are in THIRD_PARTY.md.
