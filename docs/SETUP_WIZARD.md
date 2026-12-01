# Setup wizard

A fresh installation has no `.env`. Starting it serves the setup wizard instead of the application; finishing the wizard turns the same running server into the application.

## In the browser

1. `./hywarp service start` (or `./hywarp start`) prints:

   ```
   Setup required. Open http://127.0.0.1:8080 in a browser and enter this one-time access secret:

       4kkCjYBdMP5Z0SUZXXW5xsncDLpI2DlncBtD3VPJz5Y
   ```

   Set `BIND_HOST` and `PORT` in the environment to listen elsewhere during setup
2. Step 1 asks for the secret. Five wrong guesses from one address lock that address out for 15 minutes. The right secret starts a wizard session (an `HttpOnly`, `SameSite=Strict` cookie scoped to `/api/v1/setup`, plus a CSRF token); at most eight sessions are kept, the oldest dropped first
3. Step 2, server: public URL, bind address, port, and whether a reverse proxy is in front
4. Step 3, database: SQLite (a file path, relative to the installation folder) or a database server's URL. The server connects before accepting the answer
5. Step 4, the first admin: name, email, password (12 to 256 characters)
6. Step 5, review (the database password masked), then install

Install migrates the database, creates the admin, and writes `.env` (mode 0600) last, so a failure leaves nothing half written. If the email already has an account in that database, step 4 shows it as a field error. If the database already has an admin, because another server of the installation was set up on it first, install creates no account and joins it: the server writes its own `.env` and serves the installation, and its existing admin signs in ([ADR 0024](adr/0024-several-instances.md)). The browser then goes to the sign-in page.

The secret lives only in the server's memory and its log (`logs/hywarp.log`, private to the user). It stops working the moment setup completes. A new start without `.env` prints a new one.

## In the terminal

`./hywarp setup` asks the same questions, checking each step as it goes, and writes the same `.env`. Passwords are not echoed on a terminal; piped input works too, one answer per line, which is how `scripts/smoke-test.sh` sets up:

```sh
printf '\n8080\n\n\nsqlite\n\nAda\nada@example.com\n%s\n%s\n\n' "$pw" "$pw" | ./hywarp setup
```

## Afterwards

- Change settings by editing `.env` and restarting; `./hywarp config check` validates it first. `.env.example` lists every setting
- A port or bind address chosen in the wizard takes effect at the next start; the wizard keeps serving on the address it started on
- To start over, stop the server, remove `.env` (and the database), and start again
- A lost admin password: `./hywarp admin reset-password <email>` (add `--disable-totp` for a lost authenticator) on the server
