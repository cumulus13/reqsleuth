//! Binary entry point for `reqsleuth`.

use std::process::ExitCode;

use clap::Parser;
use reqsleuth::cli::Cli;
use clap_version_flag::colorful_version;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 2 && (args[1] == "-V" || args[1] == "--version") {
        let version = colorful_version!();
        version.print_and_exit();
    }
    match reqsleuth::run(Cli::parse()) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(2)
        }
    }
}
