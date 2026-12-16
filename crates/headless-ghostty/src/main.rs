//! The `headless-ghostty` binary. See the crate documentation for usage.

use std::process::ExitCode;

use clap::Parser;
use headless_ghostty::cli::Args;

fn main() -> ExitCode {
    let args = Args::parse();
    match headless_ghostty::run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("headless-ghostty: {error}");
            ExitCode::from(2)
        }
    }
}
