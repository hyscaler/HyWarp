// SPDX-License-Identifier: AGPL-3.0-or-later

//! How a server is detached and ended on Windows. Only Windows compiles
//! this file, so the tests that hold it run there, and mutation testing,
//! which runs on Linux, leaves it out (`.cargo/mutants.toml`).

use std::process::{Command, Stdio};

use super::{Error, Paths, io_error, private_options};

/// No console, and its own process group, so closing this console does not
/// end it.
pub(super) fn detach(command: &mut Command) {
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    std::os::windows::process::CommandExt::creation_flags(
        command,
        DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
    );
}

/// Asks the server to stop through the stop file, or with `force` ends it
/// with `taskkill /F`.
pub(super) fn end(paths: &Paths, pid: u32, force: bool) -> Result<(), Error> {
    if force {
        // taskkill fails when the process is already gone, which is the goal.
        return Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(drop)
            .map_err(io_error(format_args!("kill pid {pid}")));
    }
    let path = paths.stop_file();
    private_options()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .map(drop)
        .map_err(io_error(format_args!("write {}", path.display())))
}
