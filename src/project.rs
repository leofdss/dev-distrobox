use crate::{
    containers::{BACKEND_HEADER, Backend, ConfiguredBackend},
    hardware,
};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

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

    pub fn post_install_script(&self) -> io::Result<Option<PathBuf>> {
        let script = self.directory.join("box_post_install.sh");
        Ok(is_regular_file(&script)?.then_some(script))
    }

    pub fn configured_backend(&self) -> io::Result<Option<ConfiguredBackend>> {
        let distrobox = self.manifest_file(Backend::Distrobox);
        let has_distrobox = is_regular_file(&distrobox)?;
        let legacy_backend = if has_distrobox {
            legacy_backend(&distrobox)?
        } else {
            None
        };
        if is_regular_file(&self.manifest_file(Backend::Toolbx))? {
            if !has_distrobox {
                return Ok(Some(ConfiguredBackend::Toolbx));
            }
            // An old Toolbx manifest can stay in place after migration.
            if legacy_backend == Some(Backend::Toolbx) {
                return Ok(Some(ConfiguredBackend::LegacyToolbx));
            }
            return Ok(None);
        }
        Ok(match legacy_backend {
            Some(Backend::Distrobox) => Some(ConfiguredBackend::Distrobox),
            Some(Backend::Toolbx) => Some(ConfiguredBackend::LegacyToolbx),
            None => None,
        })
    }

    pub fn manifest_for(&self, backend: Backend) -> io::Result<Option<PathBuf>> {
        let configured = self.manifest_file(backend);
        if is_regular_file(&configured)? {
            return Ok(Some(configured));
        }
        if backend == Backend::Toolbx {
            let legacy = self.manifest_file(Backend::Distrobox);
            if is_regular_file(&legacy)? {
                return Ok(Some(legacy));
            }
        }
        Ok(None)
    }

    pub fn init_manifest(&self, backend: Backend) -> io::Result<()> {
        let path = self.manifest_file(backend);
        let manifest = backend.default_manifest(self.name(), &hardware::detect());
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| {
                io::Error::new(error.kind(), format!("{}: {error}", path.display()))
            })?;
        file.write_all(manifest.as_bytes())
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
