use super::toolbx_manifest;
use crate::{
    process::{capture, exit_code},
    project::Project,
};
use std::{
    ffi::OsString,
    io::{self, Write},
    os::fd::AsFd,
    process::{Command, ExitCode, Stdio},
};

#[derive(Debug)]
pub(super) struct Container {
    id: String,
    pub(super) status: String,
}

pub(super) fn container(name: &str) -> io::Result<Option<Container>> {
    // Use Podman's formatted listing because Toolbx only has a human-readable table.
    let listing = capture(
        Command::new("podman").args([
            "ps",
            "--all",
            "--no-trunc",
            "--filter",
            "label=com.github.containers.toolbox=true",
            "--format",
            "{{.Names}}\t{{.ID}}\t{{.Status}}",
        ]),
        "listing Toolbx containers",
    )?;
    for line in listing.lines() {
        if let Some((listed_name, fields)) = line.split_once('\t')
            && listed_name == name
        {
            let (id, status) = fields
                .split_once('\t')
                .filter(|(id, status)| !id.is_empty() && !status.is_empty())
                .ok_or_else(|| io::Error::other("invalid Toolbx container listing"))?;
            return Ok(Some(Container {
                id: id.to_owned(),
                status: status.to_owned(),
            }));
        }
    }
    Ok(None)
}

pub(super) fn stop(name: &str) -> io::Result<ExitCode> {
    let Some(container) = container(name)? else {
        return Ok(ExitCode::SUCCESS);
    };
    Command::new("podman")
        .args(["stop", "--ignore", &container.id])
        .status()
        .map(exit_code)
}

pub(super) fn remove(name: &str) -> io::Result<ExitCode> {
    let Some(container) = container(name)? else {
        return Ok(ExitCode::SUCCESS);
    };
    // Target the ID from the filtered list so a different container that later
    // uses this name cannot be removed.
    Command::new("podman")
        .args(["rm", "--force", "--ignore", &container.id])
        .status()
        .map(exit_code)
}

pub(super) fn enter_command(name: &str, command: Option<&[OsString]>) -> Command {
    let mut process = Command::new("toolbox");
    if let Some(command) = command {
        process
            .args(["run", "--container", name, "--"])
            .args(command);
    } else {
        process.args(["enter", "--container", name]);
    }
    process
}

pub(super) fn create(name: &str, image: &str) -> io::Result<ExitCode> {
    let diagnostics = io::stderr().as_fd().try_clone_to_owned()?;
    let status = create_command(name, image)
        .stdin(Stdio::null())
        .stdout(Stdio::from(diagnostics))
        .status()?;
    if status.success() && container(name)?.is_none() {
        return Err(io::Error::other(
            "Toolbx succeeded without creating the project container",
        ));
    }
    Ok(exit_code(status))
}

fn create_command(name: &str, image: &str) -> Command {
    let mut command = Command::new("toolbox");
    command.args(["-y", "create", "--image", image, name]);
    command
}

pub(super) fn rebuild(
    project: &Project,
    dry_run: bool,
    preview_context: Option<&str>,
) -> io::Result<ExitCode> {
    let image = toolbx_manifest::read_image(project)?;
    let name = project.name();
    if dry_run {
        let mut stdout = io::stdout().lock();
        if let Some(context) = preview_context {
            writeln!(stdout, "{context}")?;
        }
        writeln!(stdout, "toolbox -y create --image {image} {name}")?;
        return Ok(ExitCode::SUCCESS);
    }

    // Find or download the image before removing the current container.
    let status = Command::new("podman")
        .args(["image", "exists", &image])
        .stdin(Stdio::null())
        .status()?;
    match status.code() {
        Some(0) => {}
        Some(1) if !image.starts_with("localhost/") => {
            capture(
                Command::new("podman").args(["pull", &image]),
                "pulling the Toolbx image",
            )?;
        }
        Some(1) => {
            return Err(io::Error::other(format!(
                "local Toolbx image {image} is missing"
            )));
        }
        _ => return Err(io::Error::other("checking for the Toolbx image failed")),
    }

    let status = remove(name)?;
    if status != ExitCode::SUCCESS {
        return Ok(status);
    }
    create(name, &image)
}
