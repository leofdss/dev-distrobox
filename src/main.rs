use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let argument = args.next();
    if args.next().is_none() {
        match argument.as_deref() {
            None => return print_help(),
            Some(arg) if arg == "-h" || arg == "--help" => return print_help(),
            Some(arg) if arg == "-V" || arg == "--version" => {
                println!("devdistrobox {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
    }

    eprintln!("Use --help to see the available options.");
    ExitCode::from(2)
}

fn print_help() -> ExitCode {
    println!("Usage: devdistrobox [--help | --version]");
    ExitCode::SUCCESS
}
