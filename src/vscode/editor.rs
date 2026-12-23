use crate::{containers::Backend, process::capture, project::Project};
use std::{
    env,
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::{self, Write as _},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const FLATPAK_ID: &str = "com.visualstudio.code";
const DEV_CONTAINERS: &str = "ms-vscode-remote.remote-containers";

#[derive(Debug, PartialEq, Eq)]
pub enum Editor {
    Native,
    Flatpak,
}

impl Editor {
    pub(super) fn find(preferred: Option<Self>) -> io::Result<Self> {
        if preferred != Some(Self::Flatpak) && Self::Native.is_available()? {
            return Ok(Self::Native);
        }
        if preferred != Some(Self::Native) && Self::Flatpak.is_available()? {
            return Ok(Self::Flatpak);
        }
        let message = match preferred {
            Some(Self::Native) => "Native VS Code is unavailable (code was not found in PATH)",
            Some(Self::Flatpak) => "Flatpak VS Code is unavailable (com.visualstudio.code)",
            None => "VS Code is unavailable (code or Flatpak com.visualstudio.code)",
        };
        Err(io::Error::new(io::ErrorKind::NotFound, message))
    }

    fn is_available(&self) -> io::Result<bool> {
        let output = match self {
            Self::Native => self.command().arg("--version").output(),
            Self::Flatpak => Command::new("flatpak").args(["info", FLATPAK_ID]).output(),
        };
        match output {
            Ok(output) if *self == Self::Native && !output.status.success() => {
                Err(io::Error::other("code --version failed"))
            }
            Ok(output) => Ok(output.status.success()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub(super) fn open(&self, backend: Backend, project: &Project) -> io::Result<()> {
        let workspace = project.directory().to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "VS Code needs a UTF-8 project path",
            )
        })?;
        let engine = backend.engine()?;
        let user = backend.workspace_user(project.name(), project.directory())?;
        let user_dir = self.user_dir()?;
        fs::create_dir_all(&user_dir)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(user_dir.join(".devdistrobox.lock"))?;
        lock.try_lock()
            .map_err(|error| io::Error::other(format!("VS Code setup is locked: {error}")))?;

        let engine_path = if *self == Self::Flatpak {
            let wrapper = user_dir.join(format!("devdistrobox-{engine}"));
            seed_config(
                &wrapper,
                &format!("#!/bin/sh\nexec flatpak-spawn --host {engine} \"$@\"\n"),
                0o700,
            )?;
            wrapper.into_os_string().into_string().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "VS Code needs a UTF-8 config path",
                )
            })?
        } else {
            engine.to_owned()
        };
        seed_config(
            &user_dir.join("settings.json"),
            &format!(
                "{{\"dev.containers.dockerPath\": {}}}\n",
                json_string(&engine_path)
            ),
            0o600,
        )?;
        seed_config(
            &user_dir
                .join("globalStorage")
                .join(DEV_CONTAINERS)
                .join("nameConfigs")
                .join(format!("{}.json", project.name())),
            &format!("{{\"remoteUser\": {}}}\n", json_string(&user)),
            0o600,
        )?;

        let extensions = capture(
            self.command().arg("--list-extensions"),
            "listing VS Code extensions",
        )?;
        if !extensions
            .lines()
            .any(|name| name.eq_ignore_ascii_case(DEV_CONTAINERS))
        {
            run_editor(
                self.command().args(["--install-extension", DEV_CONTAINERS]),
                "installing the VS Code Dev Containers extension",
            )?;
        }
        run_editor(
            self.command()
                .args(["--folder-uri", &folder_uri(project.name(), workspace)]),
            "opening the project in VS Code",
        )
    }

    fn user_dir(&self) -> io::Result<PathBuf> {
        if *self == Self::Native {
            if let Some(portable) = env_path("VSCODE_PORTABLE") {
                return Ok(portable.join("user-data/User"));
            }
            if let Some(config) = env_path("VSCODE_APPDATA").or_else(|| env_path("XDG_CONFIG_HOME"))
            {
                return Ok(config.join("Code/User"));
            }
        }
        let home = env_path("HOME")
            .ok_or_else(|| io::Error::other("HOME is required for VS Code settings"))?;
        Ok(match self {
            Self::Native => home.join(".config/Code/User"),
            Self::Flatpak => home
                .join(".var/app")
                .join(FLATPAK_ID)
                .join("config/Code/User"),
        })
    }

    fn command(&self) -> Command {
        let mut command = match self {
            Self::Native => Command::new("code"),
            Self::Flatpak => {
                let mut command = Command::new("flatpak");
                command.args(["run", FLATPAK_ID]);
                command
            }
        };
        command
            .env_remove("VSCODE_IPC_HOOK_CLI")
            .stdin(Stdio::null());
        command
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn run_editor(command: &mut Command, operation: &str) -> io::Result<()> {
    let status = command.status()?;
    if status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!("{operation} failed ({status})")))
}

fn seed_config(path: &Path, contents: &str, mode: u32) -> io::Result<()> {
    if path.try_exists()? {
        return Ok(());
    }
    let directory = path
        .parent()
        .expect("VS Code config has a parent directory");
    fs::create_dir_all(directory)?;
    // The setup lock serializes retries. A hard link also protects files VS Code creates concurrently.
    let pending = directory.join(".devdistrobox.pending");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&pending)?;
    file.write_all(contents.as_bytes())?;
    let linked = fs::hard_link(&pending, path);
    fs::remove_file(pending)?;
    match linked {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        result => result,
    }
}

fn folder_uri(container: &str, workspace: &str) -> String {
    // Dev Containers uses the UTF-8 JSON bytes as a hex-encoded remote authority.
    let mut uri = String::from("vscode-remote://attached-container+");
    let authority = format!("{{\"containerName\":{}}}", json_string(container));
    for byte in authority.bytes() {
        write!(uri, "{byte:02x}").expect("writing to a String cannot fail");
    }
    for byte in workspace.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            write!(uri, "%{byte:02X}").expect("writing to a String cannot fail");
        }
    }
    uri
}

fn json_string(value: &str) -> String {
    let mut quoted = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\0'..='\u{1f}' => {
                write!(quoted, "\\u{:04x}", u32::from(character))
                    .expect("writing to a String cannot fail");
            }
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_the_container_name_and_reserved_folder_characters() {
        assert_eq!(
            folder_uri("box", "/work/é #?%"),
            concat!(
                "vscode-remote://attached-container+",
                "7b22636f6e7461696e65724e616d65223a22626f78227d",
                "/work/%C3%A9%20%23%3F%25"
            )
        );
    }
}
