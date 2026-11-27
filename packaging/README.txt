HyWarp

This folder is the whole installation: the hywarp binary, and the files it
creates next to it (.env, data/, logs/, run/). Run it as an ordinary user;
it refuses to run as root.

Quick start

  ./hywarp service start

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

Start at boot

  Linux:   sudo ./install-systemd.sh

Stop the background copy first (hywarp service stop): the system then runs
the server itself.

To upgrade, stop the service, replace the binary, and start it again.
Migrations run on start. Back up .env and the database first.

Third-party notices are in THIRD_PARTY.md.
