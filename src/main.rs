//! The `bellwise` command.

use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(bellwise::cli::run(std::env::args().skip(1)))
}
