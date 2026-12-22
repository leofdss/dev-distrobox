use std::ffi::OsStr;
use std::io;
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

    pub fn manifest_file(&self) -> PathBuf {
        self.directory.join("distrobox.ini")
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
