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
    pub fn lock(&self, config_root: &Path, engine: &'static str) -> io::Result<OwnershipGuard> {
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
            engine,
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
    engine: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
enum Owner {
    Unclaimed,
    Legacy,
    Claimed,
}

impl OwnershipGuard {
    pub fn release(&self) -> io::Result<()> {
        match self.check_owner()? {
            Owner::Unclaimed => return Ok(()),
            Owner::Legacy => return Err(legacy_claim_without_container()),
            Owner::Claimed => {}
        }
        fs::remove_file(&self.owner)?;
        fs::File::open(
            self.owner
                .parent()
                .ok_or_else(|| invalid("missing owner parent"))?,
        )?
        .sync_all()?;
        Ok(())
    }

    fn check_owner(&self) -> io::Result<Owner> {
        match fs::read(&self.owner) {
            Ok(bytes) => compare_owner(&bytes, &self.directory, self.engine),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Owner::Unclaimed),
            Err(error) => Err(error),
        }
    }

    /// Call after checking container existence while holding this guard.
    /// An existing external container is never adopted without a prior claim.
    pub fn claim(&self, container_exists: bool) -> io::Result<()> {
        match self.check_owner()? {
            Owner::Claimed => return Ok(()),
            Owner::Legacy if !container_exists => return Err(legacy_claim_without_container()),
            Owner::Unclaimed if container_exists => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "container exists without a project claim; refusing to adopt it",
                ));
            }
            Owner::Legacy | Owner::Unclaimed => {}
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
        file.write_all(b"\0")?;
        file.write_all(self.engine.as_bytes())?;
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

fn legacy_claim_without_container() -> io::Error {
    io::Error::other(
        "legacy project claim has no engine and the container is missing here; select the original Distrobox engine",
    )
}

fn compare_owner(bytes: &[u8], directory: &Path, engine: &str) -> io::Result<Owner> {
    // Paths can contain arbitrary bytes except NUL. Older claims contain only the path.
    let mut fields = bytes.splitn(2, |&byte| byte == 0);
    if fields.next() != Some(directory.as_os_str().as_bytes()) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "container name is claimed by a different project directory",
        ));
    }
    match fields.next() {
        None => Ok(Owner::Legacy),
        Some(saved) if saved == engine.as_bytes() => Ok(Owner::Claimed),
        Some(saved) => Err(io::Error::other(format!(
            "project container is claimed on Distrobox engine {}; current engine is {engine}",
            String::from_utf8_lossy(saved)
        ))),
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
            compare_owner(b"/one/project", Path::new("/two/project"), "podman")
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
    }
    #[test]
    fn ownership_preserves_non_utf8_parent_bytes() {
        let path = Path::new(OsStr::from_bytes(b"/parent-\xff/project"));
        assert_eq!(
            compare_owner(b"/parent-\xff/project\0podman", path, "podman").unwrap(),
            Owner::Claimed
        );
        assert!(compare_owner(b"/parent-\xfe/project", path, "podman").is_err());
    }
}
