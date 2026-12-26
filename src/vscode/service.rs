use super::{editor::Editor, extensions, recommendations};
use crate::{containers::Backend, project::Project};
use std::{io, process::ExitCode};

pub fn open(
    backend: Backend,
    project: &Project,
    preferred: Option<Editor>,
) -> io::Result<ExitCode> {
    let editor = Editor::find(preferred)?;
    let status = backend.prepare(project)?;
    if status != ExitCode::SUCCESS {
        return Ok(status);
    }
    let recommended = recommendations::read(project)?;
    let install_after_open = if recommended.is_empty() {
        false
    } else if extensions::server_available(backend, project)? {
        let status = extensions::install(backend, project, &recommended, false)?;
        if status != ExitCode::SUCCESS {
            return Ok(status);
        }
        false
    } else {
        true
    };
    editor.open(backend, project)?;
    if install_after_open {
        return extensions::install(backend, project, &recommended, true);
    }
    Ok(ExitCode::SUCCESS)
}
