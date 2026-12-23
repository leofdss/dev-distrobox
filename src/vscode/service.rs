use super::editor::Editor;
use crate::{containers, project::Project};
use std::{io, process::ExitCode};

pub fn open(project: &Project) -> io::Result<ExitCode> {
    let editor = Editor::find()?;
    let status = containers::prepare(project)?;
    if status == ExitCode::SUCCESS {
        editor.open(project)?;
    }
    Ok(status)
}
