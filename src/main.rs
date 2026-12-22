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
  box rm                     Remove the project container and release its project claim.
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
    if operation == Operation::SnapshotList {
        for key in snapshot::list(&project)? {
            println!("{key}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| io::Error::other("HOME is required for project ownership records"))?;
    let config = PathBuf::from(home).join(".config/devdistrobox");
    let editor = if operation == Operation::Code {
        Some(vscode::Editor::find()?)
    } else {
        None
    };
    let engine = distrobox::selected_engine()?;
    let guard = project.lock(&config, engine)?;
    let state = distrobox::state(project.name())?;
    let exists = state.is_some();
    if let Operation::Rollback(key) = operation {
        rollback(&project, &guard, exists, key)?;
        return Ok(ExitCode::SUCCESS);
    }
    if operation == Operation::Snapshot {
        if !exists {
            return Err(io::Error::other(
                "no project container to snapshot; run box first",
            ));
        }
        guard.claim(true)?;
        println!("{}", snapshot::save(&project)?);
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(editor) = editor {
        prepare_container(&project, &guard, exists)?;
        editor.open(&project, &config)?;
        return Ok(ExitCode::SUCCESS);
    }
    let Operation::Enter(command) = operation else {
        if exists {
            guard.claim(true)?;
        }
        if operation == Operation::Stop {
            if let Some(status) = state {
                distrobox::stop(project.name(), &status)?;
            }
            return Ok(ExitCode::SUCCESS);
        }
        let manifest = if operation == Operation::Rebuild {
            let manifest =
                manifest::ProjectManifest::find(project.directory()).map_err(|error| {
                    io::Error::other(format!("invalid project configuration: {error:?}"))
                })?;
            env::set_current_dir(manifest.project_dir())?;
            distrobox::validate(manifest.file(), manifest.name())?;
            guard.claim(exists)?;
            Some(manifest)
        } else {
            None
        };
        if exists {
            distrobox::remove(project.name())?;
        }
        if let Some(manifest) = manifest {
            distrobox::assemble(manifest.file(), manifest.name())?;
        } else {
            guard.release()?;
        }
        return Ok(ExitCode::SUCCESS);
    };
    prepare_container(&project, &guard, exists)?;
    drop(guard);
    let status = distrobox::enter(project.name(), command)?;
    Ok(ExitCode::from(
        status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(1),
    ))
}

fn prepare_container(
    project: &project::Project,
    guard: &project::OwnershipGuard,
    exists: bool,
) -> io::Result<()> {
    if exists {
        return guard.claim(true);
    }
    let manifest = manifest::ProjectManifest::find(project.directory())
        .map_err(|error| io::Error::other(format!("invalid project configuration: {error:?}")))?;
    env::set_current_dir(manifest.project_dir())?;
    distrobox::validate(manifest.file(), manifest.name())?;
    guard.claim(false)?;
    distrobox::assemble(manifest.file(), manifest.name())
}

fn rollback(
    project: &project::Project,
    guard: &project::OwnershipGuard,
    exists: bool,
    key: &OsStr,
) -> io::Result<()> {
    if exists {
        guard.claim(true)?;
    }
    let image = snapshot::SnapshotImage::find(project, key)?;
    let manifest = manifest::ProjectManifest::find(project.directory())
        .map_err(|error| io::Error::other(format!("invalid project configuration: {error:?}")))?;
    let source = manifest.with_snapshot_image(image.reference())?;
    env::set_current_dir(manifest.project_dir())?;
    distrobox::assemble_snapshot(
        &source,
        project.name(),
        image.engine(),
        image.reference(),
        true,
    )?;
    guard.claim(exists)?;
    if exists {
        distrobox::remove(project.name())?;
    }
    distrobox::assemble_snapshot(&source, project.name(), image.engine(), image.reference(), false)
        .and_then(|()| image.verify_container(project.name()))
        .map_err(|error| {
            io::Error::other(format!(
                "rollback failed: {error}. The project claim and snapshot were retained. Correct the cause and retry with `box rollback {}`.",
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
