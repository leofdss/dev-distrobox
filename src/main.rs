mod cli;
mod containers;
mod hardware;
mod preflight;
mod process;
mod project;
mod snapshots;
mod vscode;

use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    cli::run(&args)
}
