use super::command::{Operation, parse_backend, parse_operation};
use crate::{containers::Backend, preflight, project::Project, snapshots, vscode};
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
  box                        Enter the project container, creating it from its manifest if needed.
  box -- <command> [args...]  Run a command in the project container.
  box init [--backend distrobox|toolbx]
                             Write distrobox.ini or toolbox.conf for an Ubuntu container and report backend availability.
  box status                 Print the container name, engine, status, and backend selection.
  box stop                   Stop the project container.
  box rm                     Remove the project container.
  box rebuild [--dry-run]    Recreate the project container or preview its creation plan.
  box preflight [device...]  Check backend, engine access, and device paths on the host and in the container.
  box snapshot               Save the project container as a local image and print its key.
  box snapshot list          List the project snapshot keys.
  box snapshot rm <key>      Remove a local snapshot of the current project.
  box rollback <key>         Recreate the project container from the specified snapshot.
  box code [--native|--flatpak]
                             Open the project in VS Code using the project container.

Options:
  --allow-post-install       Run the project post-install script on creation or rebuild without prompting.
  --backend distrobox|toolbx  Override the project backend. Defaults to Distrobox, then Toolbx.
  -h, --help                 Show this help.
  -V, --version              Show the version.";

pub fn run(args: &[OsString]) -> ExitCode {
    let Some((preferred, args)) = parse_backend(args) else {
        return usage_error();
    };
    let separator = args
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(args.len());
    let flags: Vec<_> = args[..separator]
        .iter()
        .enumerate()
        .filter_map(|(i, arg)| (arg == "--allow-post-install").then_some(i))
        .collect();
    if flags.len() > 1 {
        return usage_error();
    }
    let allow_post_install = !flags.is_empty();
    let filtered: Vec<_> = args
        .iter()
        .enumerate()
        .filter(|(i, _)| flags.first() != Some(i))
        .map(|(_, arg)| arg.clone())
        .collect();
    if let Some(operation) = parse_operation(&filtered) {
        if allow_post_install
            && !matches!(
                operation,
                Operation::Enter(_) | Operation::Code(_) | Operation::Rebuild { .. }
            )
        {
            return usage_error();
        }
        return match dispatch(operation, preferred, allow_post_install) {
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

fn dispatch(
    operation: Operation<'_>,
    preferred: Option<Backend>,
    allow_post_install: bool,
) -> io::Result<ExitCode> {
    let project = Project::from_directory(&env::current_dir()?)?;
    if matches!(operation, Operation::Init) {
        let backend = match preferred {
            Some(backend) => backend,
            None => prompt_backend()?,
        };
        project.init_manifest(backend)?;
        report_init(&project, backend)?;
        return Ok(ExitCode::SUCCESS);
    }
    let configured = if preferred.is_none() {
        project.configured_backend()?
    } else {
        None
    };
    let selection = Backend::resolve(preferred, configured)?;
    let backend = selection.backend();
    let manifest = project.manifest_for(backend)?;
    let selection_line = selection.describe(manifest.as_deref());
    match operation {
        Operation::Init => unreachable!("init handled before backend detection"),
        Operation::Enter(command) => backend.enter(&project, command, allow_post_install),
        Operation::Status => {
            println!("{}", backend.status(project.name())?);
            println!("{selection_line}");
            Ok(ExitCode::SUCCESS)
        }
        Operation::Stop => backend.stop(project.name()),
        Operation::Remove => backend.remove(project.name()),
        Operation::Rebuild { dry_run } => backend.rebuild(
            &project,
            dry_run,
            allow_post_install,
            dry_run.then_some(selection_line.as_str()),
        ),
        Operation::Preflight(devices) => {
            preflight::run(selection, manifest.as_deref(), &project, backend, devices)
        }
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

        Operation::Code(editor) => vscode::open(backend, &project, editor, allow_post_install),
    }
}

fn report_init(project: &Project, backend: Backend) -> io::Result<()> {
    let manifest = project.manifest_file(backend);
    let file = manifest
        .file_name()
        .unwrap_or(manifest.as_os_str())
        .to_string_lossy();
    let available = backend.is_available();
    let availability = if available {
        "available"
    } else {
        "unavailable"
    };
    writeln!(
        io::stdout().lock(),
        "Created {file} for backend {} ({} is {availability} on PATH).",
        backend.name(),
        backend.program()
    )?;
    if available {
        return Ok(());
    }
    writeln!(
        io::stderr().lock(),
        "warning: {} is unavailable on PATH; the manifest can be used where it is installed.",
        backend.program()
    )?;
    let alternative = match backend {
        Backend::Distrobox => Backend::Toolbx,
        Backend::Toolbx => Backend::Distrobox,
    };
    if alternative.is_available() {
        writeln!(
            io::stderr().lock(),
            "{} ({}) is available; run `box init --backend {}` to create its manifest.",
            alternative.label(),
            alternative.program(),
            alternative.name()
        )?;
    }
    Ok(())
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
