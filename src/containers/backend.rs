use super::{
    distrobox, distrobox_manifest,
    selection::{BackendSelection, ConfiguredBackend, available_backend, select_backend},
    toolbx, toolbx_manifest,
};
use crate::{hardware::Accelerators, process::capture};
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
    pub fn resolve(
        preferred: Option<Self>,
        configured: Option<ConfiguredBackend>,
    ) -> io::Result<BackendSelection> {
        select_backend(preferred, configured, Self::is_available)
    }

    pub fn suggested() -> Self {
        available_backend(Self::is_available).unwrap_or(Self::Distrobox)
    }

    pub fn is_available(self) -> bool {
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

    pub fn label(self) -> &'static str {
        match self {
            Self::Distrobox => "Distrobox",
            Self::Toolbx => "Toolbx",
        }
    }

    pub fn program(self) -> &'static str {
        match self {
            Self::Distrobox => "distrobox",
            Self::Toolbx => "toolbox",
        }
    }

    pub fn default_manifest(self, name: &str, accelerators: &Accelerators) -> String {
        match self {
            Self::Distrobox => distrobox_manifest::default_manifest(name, accelerators),
            Self::Toolbx => toolbx_manifest::default_manifest(accelerators),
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

    pub fn container_status(self, name: &str) -> io::Result<Option<String>> {
        match self {
            Self::Distrobox => distrobox::state(name),
            Self::Toolbx => Ok(toolbx::container(name)?.map(|row| row.status)),
        }
    }

    pub fn status(self, name: &str) -> io::Result<String> {
        let (engine, status) = match self {
            Self::Distrobox => (distrobox::selected_engine()?, distrobox::state(name)?),
            Self::Toolbx => ("podman", self.container_status(name)?),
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

    pub(super) fn enter_command(self, name: &str, command: Option<&[OsString]>) -> Command {
        match self {
            Self::Distrobox => distrobox::enter_command(name, command),
            Self::Toolbx => toolbx::enter_command(name, command),
        }
    }

    pub fn capture_command(
        self,
        name: &str,
        command: &[OsString],
        operation: &str,
    ) -> io::Result<String> {
        capture(&mut self.enter_command(name, Some(command)), operation)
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
        let output = self.capture_command(name, &command, &operation)?;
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

pub(crate) fn active_status(status: &str) -> io::Result<bool> {
    let status = status.to_ascii_lowercase();
    let word = status.split_whitespace().next().unwrap_or("");
    match word {
        "up" | "running" => Ok(true),
        "exited" | "stopped" | "created" | "configured" => Ok(false),
        _ => Err(io::Error::other(
            "unrecognized container status; refusing to assume it is stopped",
        )),
    }
}
