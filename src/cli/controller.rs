use super::command::{Operation, parse_backend, parse_operation};
use crate::{containers::Backend, project::Project, snapshots, vscode};
use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

const HELP: &str = "\
Usage: box [--backend distrobox|toolbx] [command]

Run from the project directory. The devdistrobox executable accepts the same commands.

Commands:
  box                        Enter the project container, creating it from distrobox.ini if needed.
  box -- <command> [args...]  Run a command in the project container.
  box init [--backend distrobox|toolbx]
                             Write an Ubuntu manifest for the selected backend.
  box status                 Print the container name, engine, and status.
  box stop                   Stop the project container.
  box rm                     Remove the project container.
  box rebuild [--dry-run]    Recreate the project container or preview its creation plan.
  box snapshot               Save the project container as a local image and print its key.
  box snapshot list          List the project snapshot keys.
  box snapshot rm <key>      Remove a local snapshot of the current project.
  box rollback <key>         Recreate the project container from the specified snapshot.
  box code [--native|--flatpak]
                             Open the project in VS Code using the project container.

Options:
  --backend distrobox|toolbx  Override the project backend. Defaults to Distrobox, then Toolbx.
  -h, --help                 Show this help.
  -V, --version              Show the version.";

pub fn run(args: &[OsString]) -> ExitCode {
    let Some((preferred, args)) = parse_backend(args) else {
        return usage_error();
    };
    if let Some(operation) = parse_operation(args) {
        return match dispatch(operation, preferred) {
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
    usage_error()
}

fn usage_error() -> ExitCode {
    eprintln!("Use --help to see the available options.");
    ExitCode::from(2)
}

fn dispatch(operation: Operation<'_>, preferred: Option<Backend>) -> io::Result<ExitCode> {
    let project = Project::from_directory(&env::current_dir()?)?;
    if operation == Operation::Init {
        if project.manifest_file().symlink_metadata().is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} already exists", project.manifest_file().display()),
            ));
        }
        let backend = match preferred {
            Some(backend) => backend,
            None => prompt_backend()?,
        };
        project.init_manifest(backend)?;
        return Ok(ExitCode::SUCCESS);
    }
    let preferred = match preferred {
        Some(backend) => Some(backend),
        None => project.configured_backend()?,
    };
    let backend = Backend::detect(preferred)?;
    match operation {
        Operation::Init => unreachable!("init handled before backend detection"),
        Operation::Enter(command) => backend.enter(&project, command),
        Operation::Status => {
            println!("{}", backend.status(project.name())?);
            Ok(ExitCode::SUCCESS)
        }
        Operation::Stop => backend.stop(project.name()),
        Operation::Remove => backend.remove(project.name()),
        Operation::Rebuild { dry_run } => backend.rebuild(&project, dry_run),
        Operation::Snapshot => {
            println!("{}", snapshots::save(backend, &project)?);
            Ok(ExitCode::SUCCESS)
        }
        Operation::SnapshotList => {
            for key in snapshots::list(backend, &project)? {
                println!("{key}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Operation::SnapshotRemove(key) => {
            snapshots::remove(backend, &project, key)?;
            Ok(ExitCode::SUCCESS)
        }
        Operation::Rollback(key) => snapshots::rollback(backend, &project, key),

        Operation::Code(editor) => vscode::open(backend, &project, editor),
    }
}

fn prompt_backend() -> io::Result<Backend> {
    let suggested = Backend::suggested();
    let mut input = String::new();
    let mut prompt = io::stderr().lock();
    loop {
        write!(
            prompt,
            "Container backend (distrobox/toolbx) [{}]: ",
            suggested.name()
        )?;
        prompt.flush()?;
        if io::stdin().read_line(&mut input)? == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "no backend selected; pass box init --backend distrobox or box init --backend toolbx",
            ));
        }
        let answer = input.trim();
        if answer.is_empty() {
            return Ok(suggested);
        }
        if let Some(backend) = Backend::from_name(answer) {
            return Ok(backend);
        }
        writeln!(prompt, "Enter distrobox or toolbx.")?;
        input.clear();
    }
}
