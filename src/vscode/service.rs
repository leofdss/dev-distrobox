use super::{editor::Editor, extensions, recommendations};
use crate::{containers::Backend, project::Project};
use std::{io, process::ExitCode};

pub fn open(
    backend: Backend,
    project: &Project,
    preferred: Option<Editor>,
    allow_post_install: bool,
) -> io::Result<ExitCode> {
    let editor = Editor::find(preferred)?;
    let status = backend.prepare(project, allow_post_install)?;
    if status != ExitCode::SUCCESS {
        return Ok(status);
    }
    let recommended = match recommendations::read(project) {
        Ok(recommended) => recommended,
        Err(error) => {
            eprintln!("warning: could not read recommended VS Code extensions: {error}");
            Vec::new()
        }
    };
    let available = if recommended.is_empty() {
        false
    } else {
        match extensions::server_available(backend, project) {
            Ok(available) => available,
            Err(error) => {
                eprintln!("warning: could not check the project container VS Code Server: {error}");
                false
            }
        }
    };
    if available {
        install_extensions(backend, project, &recommended, false);
    }
    editor.open(backend, project)?;
    if !recommended.is_empty() && !available {
        install_extensions(backend, project, &recommended, true);
    }
    Ok(ExitCode::SUCCESS)
}

fn install_extensions(backend: Backend, project: &Project, recommended: &[String], wait: bool) {
    match extensions::install(backend, project, recommended, wait) {
        Ok(status) if status == ExitCode::SUCCESS => {}
        Ok(_) => eprintln!("warning: could not install recommended VS Code extensions"),
        Err(error) => {
            eprintln!("warning: could not install recommended VS Code extensions: {error}");
        }
    }
}
