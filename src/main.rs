//! Binary entry point for `reqsleuth`.

use std::process::ExitCode;

use clap::Parser;
use reqsleuth::cli::Cli;

fn main() -> ExitCode {
    match reqsleuth::run(Cli::parse()) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(2)
        }
    }
}
