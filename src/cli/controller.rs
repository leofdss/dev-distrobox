use super::command::{Operation, parse_operation};
use crate::{containers, project::Project, snapshots, vscode};
use std::{env, ffi::OsString, io, process::ExitCode};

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
  box code [--native|--flatpak]
                             Open the project in VS Code using the project container.

Options:
  -h, --help                 Show this help.
  -V, --version              Show the version.";

pub fn run(args: &[OsString]) -> ExitCode {
    if let Some(operation) = parse_operation(args) {
        return match dispatch(operation) {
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

fn dispatch(operation: Operation<'_>) -> io::Result<ExitCode> {
    let project = Project::from_directory(&env::current_dir()?)?;
    match operation {
        Operation::Enter(command) => containers::enter(&project, command),
        Operation::Stop => containers::stop(project.name()),
        Operation::Remove => containers::remove(project.name()),
        Operation::Rebuild => containers::rebuild(&project),
        Operation::Snapshot => {
            println!("{}", snapshots::save(&project)?);
            Ok(ExitCode::SUCCESS)
        }
        Operation::SnapshotList => {
            for key in snapshots::list(&project)? {
                println!("{key}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Operation::Rollback(key) => snapshots::rollback(&project, key),

        Operation::Code(editor) => vscode::open(&project, editor),
    }
}
