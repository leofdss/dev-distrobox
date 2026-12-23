use super::repository;
use crate::{containers::Backend, project::Project};
use std::{ffi::OsStr, io, process::ExitCode};

pub fn save(backend: Backend, project: &Project) -> io::Result<String> {
    if !backend.exists(project.name())? {
        return Err(io::Error::other(
            "no project container to snapshot; run box first",
        ));
    }
    repository::save(backend, project)
}

pub fn rollback(backend: Backend, project: &Project, key: &OsStr) -> io::Result<ExitCode> {
    let image = repository::SnapshotImage::find(backend, project, key)?;
    let command = match backend {
        Backend::Distrobox => "box --backend distrobox rollback",
        Backend::Toolbx => "box --backend toolbx rollback",
    };
    backend
        .restore_snapshot(project, image.engine(), image.reference())
        .and_then(|status| {
            if status == ExitCode::SUCCESS {
                image.verify_container(project.name())?;
            }
            Ok(status)
        })
        .map_err(|error| {
            io::Error::other(format!(
                "rollback failed: {error}. The snapshot was retained. Correct the cause and retry with `{command} {}`.",
                key.to_string_lossy()
            ))
        })
}
