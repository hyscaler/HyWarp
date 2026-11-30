// SPDX-License-Identifier: AGPL-3.0-or-later

//! Process entry point; everything else is in the library.

use std::process::ExitCode;

mod tty;

fn main() -> ExitCode {
    hywarp_service::private_umask();
    let exe = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map(hywarp::plain_path)
        .unwrap_or_default();
    // Variables that are not UTF-8 are dropped; none of ours can be.
    let env = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let home = hywarp::home(&env, &exe);
    let mut input = tty::input();
    ExitCode::from(hywarp::run(hywarp::Context {
        args: std::env::args_os().collect(),
        env,
        home,
        euid: hywarp_service::effective_uid(),
        server: (exe, vec!["start".into()]),
        input: &mut *input,
        out: &mut std::io::stdout(),
        err: &mut std::io::stderr(),
    }))
}
