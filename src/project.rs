//! Project ownership. Hold the guard across lookup, claim, creation and entry decisions.
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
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

    /// `config_root` is explicitly supplied, normally ~/.config/devdistrobox.
    /// The OS releases the stable lock file when its handle closes.
    pub fn lock(&self, config_root: &Path) -> io::Result<OwnershipGuard> {
        let owners = config_root.join("projects");
        fs::create_dir_all(&owners)?;
        let lock_path = owners.join(format!("{}.lock", self.name));
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)?;
        lock.try_lock().map_err(|error| {
            io::Error::other(format!("container name {} is locked: {error}", self.name))
        })?;
        let guard = OwnershipGuard {
            owner: owners.join(format!("{}.owner", self.name)),
            _lock: lock,
            temporary: owners.join(format!("{}.pending", self.name)),
            directory: self.directory.clone(),
        };
        guard.check_owner()?;
        Ok(guard)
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

/// Drop releases the lock. A claim survives failed or interrupted creation so
/// a retry by the same canonical project can recognize its container.
#[derive(Debug)]
pub struct OwnershipGuard {
    owner: PathBuf,
    _lock: fs::File,
    temporary: PathBuf,
    directory: PathBuf,
}

impl OwnershipGuard {
    pub fn release(&self) -> io::Result<()> {
        if self.check_owner()? {
            fs::remove_file(&self.owner)?;
            fs::File::open(
                self.owner
                    .parent()
                    .ok_or_else(|| invalid("missing owner parent"))?,
            )?
            .sync_all()?;
        }
        Ok(())
    }

    fn check_owner(&self) -> io::Result<bool> {
        match fs::read(&self.owner) {
            Ok(bytes) => compare_owner(&bytes, &self.directory).map(|()| true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Call after checking container existence while holding this guard.
    /// An existing external container is never adopted without a prior claim.
    pub fn claim(&self, container_exists: bool) -> io::Result<()> {
        if self.check_owner()? {
            return Ok(());
        }
        if container_exists {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "container exists without a project claim; refusing to adopt it",
            ));
        }
        // Write then rename inside the locked namespace; interrupted writes
        // cannot leave a partially written ownership record.
        let temporary = &self.temporary;
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(temporary)?;
        file.write_all(self.directory.as_os_str().as_bytes())?;
        file.sync_all()?;
        fs::rename(temporary, &self.owner)?;
        fs::File::open(
            self.owner
                .parent()
                .ok_or_else(|| invalid("missing owner parent"))?,
        )?
        .sync_all()?;
        Ok(())
    }
}

fn compare_owner(bytes: &[u8], directory: &Path) -> io::Result<()> {
    if bytes == directory.as_os_str().as_bytes() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "container name is claimed by a different project directory",
        ))
    }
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
    #[test]
    fn different_canonical_paths_conflict() {
        assert_eq!(
            compare_owner(b"/one/project", Path::new("/two/project"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
    }
    #[test]
    fn ownership_preserves_non_utf8_parent_bytes() {
        let bytes = b"/parent-\xff/project";
        let path = Path::new(OsStr::from_bytes(bytes));
        assert!(compare_owner(bytes, path).is_ok());
        assert!(compare_owner(b"/parent-\xfe/project", path).is_err());
    }
}
