use super::distrobox;
use crate::project::Project;
use std::{ffi::OsString, io, process::ExitCode};

pub fn enter(project: &Project, command: Option<&[OsString]>) -> io::Result<ExitCode> {
    let status = prepare(project)?;
    if status != ExitCode::SUCCESS {
        return Ok(status);
    }
    distrobox::enter(project.name(), command)
}

pub fn rebuild(project: &Project, dry_run: bool) -> io::Result<ExitCode> {
    let file = project.manifest_file();
    let status = distrobox::validate(&file, project.name(), dry_run)?;
    if dry_run || status != ExitCode::SUCCESS {
        return Ok(status);
    }
    let status = distrobox::remove(project.name())?;
    if status != ExitCode::SUCCESS {
        return Ok(status);
    }
    distrobox::assemble(&file, project.name())
}

pub fn prepare(project: &Project) -> io::Result<ExitCode> {
    if distrobox::exists(project.name())? {
        return Ok(ExitCode::SUCCESS);
    }
    distrobox::assemble(&project.manifest_file(), project.name())
}
