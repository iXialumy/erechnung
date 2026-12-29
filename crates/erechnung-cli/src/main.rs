use std::process::ExitCode;

use clap::Parser;
use erechnung_cli::error::{EXIT_SUCCESS, EXIT_VALIDATION_ERROR};
use erechnung_cli::{Cli, run};

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let is_help_or_version = matches!(
                err.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            );
            let _ = err.print();
            return if is_help_or_version {
                ExitCode::from(EXIT_SUCCESS)
            } else {
                ExitCode::from(EXIT_VALIDATION_ERROR)
            };
        }
    };

    match run(cli) {
        Ok(()) => ExitCode::from(EXIT_SUCCESS),
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(err.exit_code())
        }
    }
}
