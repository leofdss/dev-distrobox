use crate::containers::Backend;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

// A comment keeps generated manifests usable directly with Distrobox Assemble.
const BACKEND_HEADER: &str = "# devdistrobox backend: ";

#[derive(Debug)]
pub struct Project {
    directory: PathBuf,
    name: String,
}

impl Project {
    pub fn from_directory(directory: &Path) -> io::Result<Self> {
        let directory = directory.canonicalize()?;
        if !directory.is_dir() {
            return Err(invalid("project path is not a directory"));
        }
        let name = directory
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| invalid("project directory needs a UTF-8 container name"))?;
        validate_name(name)?;
        Ok(Self {
            name: name.to_owned(),
            directory,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn manifest_file(&self) -> PathBuf {
        self.directory.join("distrobox.ini")
    }

    pub fn configured_backend(&self) -> io::Result<Option<Backend>> {
        let path = self.manifest_file();
        match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => return Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        }
        let file = File::open(path)?;
        let mut line = Vec::new();
        BufReader::new(file).read_until(b'\n', &mut line)?;
        let Some(value) = line.strip_prefix(BACKEND_HEADER.as_bytes()) else {
            return Ok(None);
        };
        std::str::from_utf8(value)
            .ok()
            .and_then(|value| Backend::from_name(value.trim()))
            .map(Some)
            .ok_or_else(|| {
                invalid("invalid backend in distrobox.ini: expected distrobox or toolbx")
            })
    }

    pub fn init_manifest(&self, backend: Backend) -> io::Result<()> {
        let path = self.manifest_file();
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| {
                io::Error::new(error.kind(), format!("{}: {error}", path.display()))
            })?;
        file.write_all(default_manifest(self.name(), backend).as_bytes())
    }
}

fn default_manifest(name: &str, backend: Backend) -> String {
    let image = match backend {
        Backend::Distrobox => "mcr.microsoft.com/devcontainers/base:ubuntu24.04",
        Backend::Toolbx => "quay.io/toolbx/ubuntu-toolbox:24.04",
    };
    format!(
        "{BACKEND_HEADER}{}\n[{name}]\nimage={image}\n",
        backend.name()
    )
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn validate_name(name: &str) -> io::Result<()> {
    let bytes = name.as_bytes();
    if bytes.is_empty()
        || !bytes[0].is_ascii_alphanumeric()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(b))
    {
        return Err(invalid(
            "container name must start with an ASCII letter or digit and contain only ASCII letters, digits, _, . or -",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_engine_name_characters() {
        assert!(validate_name("project_1.test-dev").is_ok());
    }
    #[test]
    fn rejects_names_that_cannot_be_container_names() {
        for name in ["", "-project", "has space", "é", "../x", "a/b"] {
            assert!(validate_name(name).is_err(), "{name}");
        }
    }
}
