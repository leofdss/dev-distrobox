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

    pub fn manifest_file(&self, backend: Backend) -> PathBuf {
        let name = match backend {
            Backend::Distrobox => "distrobox.ini",
            Backend::Toolbx => "toolbox.conf",
        };
        self.directory.join(name)
    }

    pub fn configured_backend(&self) -> io::Result<Option<Backend>> {
        let distrobox = self.manifest_file(Backend::Distrobox);
        let has_distrobox = is_regular_file(&distrobox)?;
        let legacy_backend = if has_distrobox {
            legacy_backend(&distrobox)?
        } else {
            None
        };
        if is_regular_file(&self.manifest_file(Backend::Toolbx))? {
            // An old Toolbx manifest can stay in place after migration.
            return Ok((!has_distrobox || legacy_backend == Some(Backend::Toolbx))
                .then_some(Backend::Toolbx));
        }
        Ok(legacy_backend)
    }

    pub fn init_manifest(&self, backend: Backend) -> io::Result<()> {
        let path = self.manifest_file(backend);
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

fn is_regular_file(path: &Path) -> io::Result<bool> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn legacy_backend(path: &Path) -> io::Result<Option<Backend>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut line = Vec::new();
    BufReader::new(file).read_until(b'\n', &mut line)?;
    let Some(value) = line.strip_prefix(BACKEND_HEADER.as_bytes()) else {
        return Ok(None);
    };
    std::str::from_utf8(value)
        .ok()
        .and_then(|value| Backend::from_name(value.trim()))
        .map(Some)
        .ok_or_else(|| invalid("invalid backend in distrobox.ini: expected distrobox or toolbx"))
}

fn default_manifest(name: &str, backend: Backend) -> String {
    match backend {
        Backend::Distrobox => format!(
            "{BACKEND_HEADER}distrobox\n[{name}]\nimage=mcr.microsoft.com/devcontainers/base:ubuntu26.04\n"
        ),
        Backend::Toolbx => {
            "[general]\nimage = \"quay.io/toolbx/ubuntu-toolbox:26.04\"\n".to_owned()
        }
    }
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
    fn distrobox_manifest_defaults_to_ubuntu_26_04() {
        assert_eq!(
            default_manifest("project", Backend::Distrobox),
            "# devdistrobox backend: distrobox\n[project]\nimage=mcr.microsoft.com/devcontainers/base:ubuntu26.04\n"
        );
    }

    #[test]
    fn toolbx_manifest_defaults_to_ubuntu_26_04() {
        assert_eq!(
            default_manifest("project", Backend::Toolbx),
            "[general]\nimage = \"quay.io/toolbx/ubuntu-toolbox:26.04\"\n"
        );
    }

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
