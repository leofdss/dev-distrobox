mod distrobox;
mod manifest;
mod project;

use std::{env, io, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let command = parse_command(&args).map(<[_]>::to_vec);
    if args.is_empty() || command.is_some() {
        return match run(command.as_deref()) {
            Ok(status) => ExitCode::from(
                status
                    .code()
                    .and_then(|code| u8::try_from(code).ok())
                    .unwrap_or(1),
            ),
            Err(error) => {
                eprintln!("devdistrobox: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if args.len() == 1 {
        if args[0] == "--help" || args[0] == "-h" {
            println!(
                "Usage: devdistrobox [--help | --version]\n\nEnter the current project's container, creating it from distrobox.ini when needed."
            );
            return ExitCode::SUCCESS;
        }
        if args[0] == "--version" || args[0] == "-V" {
            println!("devdistrobox {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
    }
    eprintln!("Use --help to see the available options.");
    ExitCode::from(2)
}

fn run(command: Option<&[std::ffi::OsString]>) -> io::Result<std::process::ExitStatus> {
    let project = project::Project::from_directory(&env::current_dir()?)?;
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| io::Error::other("HOME is required for project ownership records"))?;
    let guard = project.lock(&std::path::PathBuf::from(home).join(".config/devdistrobox"))?;
    let exists = distrobox::exists(project.name())?;
    if exists {
        guard.claim(true)?;
    } else {
        let manifest = manifest::ProjectManifest::find(project.directory()).map_err(|error| {
            io::Error::other(format!("invalid project configuration: {error:?}"))
        })?;
        env::set_current_dir(manifest.project_dir())?;
        distrobox::validate(manifest.file(), manifest.name())?;
        guard.claim(false)?;
        distrobox::assemble(manifest.file(), manifest.name())?;
    }
    drop(guard);
    distrobox::enter(project.name(), command)
}

fn parse_command(args: &[std::ffi::OsString]) -> Option<&[std::ffi::OsString]> {
    match args {
        [separator, _, ..] if separator == "--" => Some(&args[1..]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bare_invocation_has_no_command() {
        assert_eq!(parse_command(&[]), None);
    }

    #[test]
    fn parses_command_after_separator() {
        let args = ["--".into(), "printf".into(), "a b".into()];
        assert_eq!(parse_command(&args), Some(&args[1..]));
    }
    #[test]
    fn rejects_empty_command_separator() {
        assert_eq!(parse_command(&["--".into()]), None);
    }
}
