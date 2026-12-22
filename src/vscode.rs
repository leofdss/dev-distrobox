use crate::{distrobox, project::Project};
use std::{
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::{self, Write as _},
    os::unix::fs::OpenOptionsExt,
    path::Path,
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
    pub fn find() -> io::Result<Self> {
        match Self::Native.command().arg("--version").output() {
            Ok(output) if output.status.success() => return Ok(Self::Native),
            Ok(_) => return Err(io::Error::other("code --version failed")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        match Command::new("flatpak").args(["info", FLATPAK_ID]).output() {
            Ok(output) if output.status.success() => Ok(Self::Flatpak),
            Ok(_) => Err(editor_missing()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(editor_missing()),
            Err(error) => Err(error),
        }
    }

    pub fn open(&self, project: &Project, config: &Path) -> io::Result<()> {
        let workspace = project.directory().to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "VS Code needs a UTF-8 project path",
            )
        })?;
        let engine = distrobox::detect_engine()?;
        let user = distrobox::workspace_user(project.name(), project.directory())?;
        let edition = match self {
            Self::Native => "native",
            Self::Flatpak => "flatpak",
        };
        let data = config.join("vscode").join(format!("{edition}-{engine}"));
        fs::create_dir_all(&data)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(data.join(".lock"))?;
        lock.try_lock()
            .map_err(|error| io::Error::other(format!("VS Code profile is locked: {error}")))?;

        let engine_path = if *self == Self::Flatpak {
            let wrapper = data.join("container-engine");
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
            &data.join("User/settings.json"),
            &format!(
                "{{\"dev.containers.dockerPath\": {}}}\n",
                json_string(&engine_path)
            ),
            0o600,
        )?;
        seed_config(
            &data
                .join("User/globalStorage")
                .join(DEV_CONTAINERS)
                .join("nameConfigs")
                .join(format!("{}.json", project.name())),
            &format!("{{\"remoteUser\": {}}}\n", json_string(&user)),
            0o600,
        )?;

        let extensions = distrobox::capture(
            self.command()
                .arg("--user-data-dir")
                .arg(&data)
                .arg("--list-extensions"),
            "listing VS Code extensions",
        )?;
        if !extensions
            .lines()
            .any(|name| name.eq_ignore_ascii_case(DEV_CONTAINERS))
        {
            run_editor(
                self.command()
                    .arg("--user-data-dir")
                    .arg(&data)
                    .args(["--install-extension", DEV_CONTAINERS]),
                "installing the VS Code Dev Containers extension",
            )?;
        }
        run_editor(
            self.command()
                .arg("--user-data-dir")
                .arg(&data)
                .args(["--folder-uri", &folder_uri(project.name(), workspace)]),
            "opening the project in VS Code",
        )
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

fn editor_missing() -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        "VS Code is unavailable (code or Flatpak com.visualstudio.code)",
    )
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
    // The profile lock serializes writers, including retries after interruption.
    let pending = path.with_extension("pending");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&pending)?;
    file.write_all(contents.as_bytes())?;
    fs::rename(pending, path)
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
