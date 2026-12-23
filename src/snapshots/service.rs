use super::{manifest, repository};
use crate::{containers, project::Project};
use std::{ffi::OsStr, io, process::ExitCode};

pub fn save(project: &Project) -> io::Result<String> {
    if !containers::exists(project.name())? {
        return Err(io::Error::other(
            "no project container to snapshot; run box first",
        ));
    }
    repository::save(project)
}

pub fn rollback(project: &Project, key: &OsStr) -> io::Result<ExitCode> {
    let image = repository::SnapshotImage::find(project, key)?;
    let source =
        manifest::with_snapshot_image(&project.manifest_file(), project.name(), image.reference())?;
    containers::assemble_snapshot(
        &source,
        project.name(),
        image.engine(),
        image.reference(),
        true,
    )?;
    let status = containers::remove(project.name())?;
    if status != ExitCode::SUCCESS {
        return Ok(status);
    }
    containers::assemble_snapshot(&source, project.name(), image.engine(), image.reference(), false)
        .and_then(|()| image.verify_container(project.name()))
        .map(|()| ExitCode::SUCCESS)
        .map_err(|error| {
            io::Error::other(format!(
                "rollback failed: {error}. The snapshot was retained. Correct the cause and retry with `box rollback {}`.",
                key.to_string_lossy()
            ))
        })
}
