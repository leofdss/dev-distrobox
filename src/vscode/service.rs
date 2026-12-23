use super::editor::Editor;
use crate::{containers, project::Project};
use std::{io, process::ExitCode};

pub fn open(project: &Project, preferred: Option<Editor>) -> io::Result<ExitCode> {
    let editor = Editor::find(preferred)?;
    let status = containers::prepare(project)?;
    if status == ExitCode::SUCCESS {
        editor.open(project)?;
    }
    Ok(status)
}
