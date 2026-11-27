// SPDX-License-Identifier: AGPL-3.0-or-later

//! Reading answers from a terminal.
//!
//! This file is excluded from the coverage gate (docs/coverage-exclusions.md):
//! the hidden password prompt needs a real terminal, which tests do not
//! have. Keep it to these few lines; everything testable lives in the
//! library.

use std::io::{self, IsTerminal};

/// Hidden prompts on a terminal, plain lines from a pipe.
pub fn input() -> Box<dyn hywarp::Input> {
    if io::stdin().is_terminal() {
        Box::new(Terminal)
    } else {
        Box::new(hywarp::Lines(Box::new(io::stdin().lock())))
    }
}

struct Terminal;

impl hywarp::Input for Terminal {
    fn line(&mut self) -> io::Result<String> {
        hywarp::Lines(Box::new(io::stdin().lock())).line()
    }

    fn secret(&mut self) -> io::Result<String> {
        rpassword::read_password()
    }
}
