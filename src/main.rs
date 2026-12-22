mod distrobox;
mod manifest;
mod project;
mod snapshot;
mod vscode;

use std::{
    env,
    ffi::{OsStr, OsString},
    io,
    path::PathBuf,
    process::ExitCode,
};

#[derive(Debug, PartialEq, Eq)]
enum Operation<'a> {
    Enter(Option<&'a [OsString]>),
    Stop,
    Remove,
    Rebuild,
    Snapshot,
    SnapshotList,
    Rollback(&'a OsStr),
    Code,
}

const HELP: &str = "\
Usage: box [command]

Run from the project directory. The devdistrobox executable accepts the same commands.

Commands:
  box                        Enter the project container, creating it from distrobox.ini if needed.
  box -- <command> [args...]  Run a command in the project container.
  box stop                   Stop the project container.
  box rm                     Remove the project container.
  box rebuild                Recreate the project container from distrobox.ini.
  box snapshot               Save the project container as a local image and print its key.
  box snapshot list          List the project snapshot keys.
  box rollback <key>         Recreate the project container from the specified snapshot.
  box code                   Open the project in VS Code using the project container.

Options:
  -h, --help                 Show this help.
  -V, --version              Show the version.";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Some(operation) = parse_operation(&args) {
        return match run(operation) {
            Ok(code) => code,
            Err(error) => {
                eprintln!("devdistrobox: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if args.len() == 1 {
        if args[0] == "--help" || args[0] == "-h" {
            println!("{HELP}");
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

fn run(operation: Operation<'_>) -> io::Result<ExitCode> {
    let project = project::Project::from_directory(&env::current_dir()?)?;
    match operation {
        Operation::Enter(command) => {
            let status = prepare_container(&project)?;
            if status != ExitCode::SUCCESS {
                return Ok(status);
            }
            distrobox::enter(project.name(), command)
        }
        Operation::Stop => distrobox::stop(project.name()),
        Operation::Remove => distrobox::remove(project.name()),
        Operation::Rebuild => {
            let file = project.manifest_file();
            let status = distrobox::validate(&file, project.name())?;
            if status != ExitCode::SUCCESS {
                return Ok(status);
            }
            let status = distrobox::remove(project.name())?;
            if status != ExitCode::SUCCESS {
                return Ok(status);
            }
            distrobox::assemble(&file, project.name())
        }
        Operation::Snapshot => {
            if !distrobox::exists(project.name())? {
                return Err(io::Error::other(
                    "no project container to snapshot; run box first",
                ));
            }
            println!("{}", snapshot::save(&project)?);
            Ok(ExitCode::SUCCESS)
        }
        Operation::SnapshotList => {
            for key in snapshot::list(&project)? {
                println!("{key}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Operation::Rollback(key) => rollback(&project, key),
        Operation::Code => {
            let home = env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .ok_or_else(|| io::Error::other("HOME is required for VS Code settings"))?;
            let config = PathBuf::from(home).join(".config/devdistrobox");
            let editor = vscode::Editor::find()?;
            let status = prepare_container(&project)?;
            if status == ExitCode::SUCCESS {
                editor.open(&project, &config)?;
            }
            Ok(status)
        }
    }
}

fn prepare_container(project: &project::Project) -> io::Result<ExitCode> {
    if distrobox::exists(project.name())? {
        return Ok(ExitCode::SUCCESS);
    }
    distrobox::assemble(&project.manifest_file(), project.name())
}

fn rollback(project: &project::Project, key: &OsStr) -> io::Result<ExitCode> {
    let image = snapshot::SnapshotImage::find(project, key)?;
    let source =
        manifest::with_snapshot_image(&project.manifest_file(), project.name(), image.reference())?;
    distrobox::assemble_snapshot(
        &source,
        project.name(),
        image.engine(),
        image.reference(),
        true,
    )?;
    let status = distrobox::remove(project.name())?;
    if status != ExitCode::SUCCESS {
        return Ok(status);
    }
    distrobox::assemble_snapshot(&source, project.name(), image.engine(), image.reference(), false)
        .and_then(|()| image.verify_container(project.name()))
        .map(|()| ExitCode::SUCCESS)
        .map_err(|error| {
            io::Error::other(format!(
                "rollback failed: {error}. The snapshot was retained. Correct the cause and retry with `box rollback {}`.",
                key.to_string_lossy()
            ))
        })
}

fn parse_operation(args: &[OsString]) -> Option<Operation<'_>> {
    match args {
        [] => Some(Operation::Enter(None)),
        [separator, _, ..] if separator == "--" => Some(Operation::Enter(Some(&args[1..]))),
        [arg] if arg == "stop" => Some(Operation::Stop),
        [arg] if arg == "rm" => Some(Operation::Remove),
        [arg] if arg == "rebuild" => Some(Operation::Rebuild),
        [arg] if arg == "snapshot" => Some(Operation::Snapshot),
        [arg, subcommand] if arg == "snapshot" && subcommand == "list" => {
            Some(Operation::SnapshotList)
        }
        [arg, key] if arg == "rollback" => Some(Operation::Rollback(key)),
        [arg] if arg == "code" => Some(Operation::Code),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bare_invocation_has_no_command() {
        assert_eq!(parse_operation(&[]), Some(Operation::Enter(None)));
    }

    #[test]
    fn parses_command_after_separator() {
        let args = ["--".into(), "printf".into(), "a b".into()];
        assert_eq!(
            parse_operation(&args),
            Some(Operation::Enter(Some(&args[1..])))
        );
    }
    #[test]
    fn rejects_empty_command_separator() {
        assert_eq!(parse_operation(&["--".into()]), None);
    }
}
