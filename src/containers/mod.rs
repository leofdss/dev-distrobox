mod distrobox;
mod distrobox_manifest;
mod service;
mod toolbx;
mod toolbx_manifest;

use crate::process::{capture, exit_code};
use std::{
    env,
    ffi::OsString,
    fs, io,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, ExitCode},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backend {
    Distrobox,
    Toolbx,
}

impl Backend {
    pub fn detect(preferred: Option<Self>) -> io::Result<Self> {
        select_backend(preferred, Self::is_available)
    }

    pub fn suggested() -> Self {
        available_backend(Self::is_available).unwrap_or(Self::Distrobox)
    }

    fn is_available(self) -> bool {
        let path = env::var_os("PATH").unwrap_or_default();
        env::split_paths(&path).any(|dir| {
            fs::metadata(dir.join(self.program())).is_ok_and(|metadata| {
                metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
            })
        })
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "distrobox" => Some(Self::Distrobox),
            "toolbx" => Some(Self::Toolbx),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Distrobox => "distrobox",
            Self::Toolbx => "toolbx",
        }
    }

    fn program(self) -> &'static str {
        match self {
            Self::Distrobox => "distrobox",
            Self::Toolbx => "toolbox",
        }
    }

    pub fn engine(self) -> io::Result<&'static str> {
        match self {
            Self::Distrobox => distrobox::detect_engine(),
            Self::Toolbx => Ok("podman"),
        }
    }

    pub fn exists(self, name: &str) -> io::Result<bool> {
        match self {
            Self::Distrobox => distrobox::exists(name),
            Self::Toolbx => Ok(toolbx::container(name)?.is_some()),
        }
    }

    pub fn status(self, name: &str) -> io::Result<String> {
        let (engine, status) = match self {
            Self::Distrobox => (distrobox::selected_engine()?, distrobox::state(name)?),
            Self::Toolbx => ("podman", toolbx::container(name)?.map(|row| row.status)),
        };
        Ok(format!(
            "{name}\t{engine}\t{}",
            status.as_deref().unwrap_or("missing")
        ))
    }

    pub fn stop(self, name: &str) -> io::Result<ExitCode> {
        match self {
            Self::Distrobox => distrobox::stop(name),
            Self::Toolbx => toolbx::stop(name),
        }
    }

    pub fn remove(self, name: &str) -> io::Result<ExitCode> {
        match self {
            Self::Distrobox => distrobox::remove(name),
            Self::Toolbx => toolbx::remove(name),
        }
    }

    fn enter_command(self, name: &str, command: Option<&[OsString]>) -> Command {
        match self {
            Self::Distrobox => distrobox::enter_command(name, command),
            Self::Toolbx => toolbx::enter_command(name, command),
        }
    }

    pub fn workspace_user(self, name: &str, directory: &Path) -> io::Result<String> {
        let command = [
            OsString::from("sh"),
            OsString::from("-c"),
            OsString::from(
                "test \"$(id -u)\" -ne 0 && test -d \"$1\" && test -w \"$1\" && test -x \"$1\" && id -un",
            ),
            OsString::from("devdistrobox"),
            directory.as_os_str().to_owned(),
        ];
        let operation = format!(
            "{} check for a non-root user with write access to the project",
            self.program()
        );
        let output = capture(&mut self.enter_command(name, Some(&command)), &operation)?;
        let user = output.trim();
        if user.is_empty() || user.chars().any(char::is_whitespace) || user == "root" {
            return Err(io::Error::other(format!(
                "{} returned an invalid workspace user",
                self.program()
            )));
        }
        Ok(user.to_owned())
    }
}

fn select_backend(
    preferred: Option<Backend>,
    available: impl Fn(Backend) -> bool,
) -> io::Result<Backend> {
    if let Some(backend) = preferred {
        return available(backend).then_some(backend).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} is unavailable on PATH", backend.program()),
            )
        });
    }
    available_backend(available).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "install Distrobox or Toolbx to manage project containers",
        )
    })
}

fn available_backend(available: impl Fn(Backend) -> bool) -> Option<Backend> {
    [Backend::Distrobox, Backend::Toolbx]
        .into_iter()
        .find(|backend| available(*backend))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_distrobox_when_both_are_available() {
        assert_eq!(select_backend(None, |_| true).unwrap(), Backend::Distrobox);
    }

    #[test]
    fn falls_back_to_toolbx_when_distrobox_is_unavailable() {
        assert_eq!(
            select_backend(None, |backend| backend == Backend::Toolbx).unwrap(),
            Backend::Toolbx
        );
    }

    #[test]
    fn reports_unavailable_explicit_backend() {
        let error = select_backend(Some(Backend::Toolbx), |backend| {
            backend == Backend::Distrobox
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
