# 0002: One binary that runs itself as a service

- Status: Accepted
- Date: 2026-11-15
- Amended by: [ADR 0024](0024-several-instances.md), 2026-12-01. Several servers may serve one installation on one PostgreSQL database, each from its own folder as below; a SQLite database still serves one server

## Context

HyScribe and HyCanvas install by unpacking an archive and running one command. Operators should not need a container runtime, a process manager or a separate web server to get started, and every platform should work the same way.

## Decision

- The frontend is embedded in the binary at build time
- `hywarp service start|stop|restart|status|log` manages a background copy of itself. An exclusive lock on `run/hywarp.lock`, held for the server's whole life, is the only truth about whether it runs; the pid lives in its own file because Windows does not allow reading a locked file
- Stopping: SIGTERM then SIGKILL on Unix; a stop file then `taskkill /F` on Windows. The server watches the stop file on every platform
- Everything an installation writes stays in its folder: `.env`, `data/`, `logs/`, `run/`, private to its user (umask 077)
- The server refuses to run as root
- Docker is supported but optional

## Consequences

- Install, upgrade and removal are file operations
- Starting at boot is left to the system's init (documented in DEPLOYMENT.md)
- The service code is platform specific and tested by running real processes
