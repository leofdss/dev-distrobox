use super::editor::Editor;
use crate::{containers::Backend, project::Project};
use std::{io, process::ExitCode};

pub fn open(
    backend: Backend,
    project: &Project,
    preferred: Option<Editor>,
) -> io::Result<ExitCode> {
    let editor = Editor::find(preferred)?;
    let status = backend.prepare(project)?;
    if status == ExitCode::SUCCESS {
        editor.open(backend, project)?;
    }
    Ok(status)
}
