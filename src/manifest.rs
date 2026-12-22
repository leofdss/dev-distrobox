use std::path::{Path, PathBuf};

/// A project's Distrobox Assemble manifest located in its root directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectManifest {
    project_dir: PathBuf,
    file: PathBuf,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    Missing { path: PathBuf },
}

impl ProjectManifest {
    /// Derives paths for a directory already validated by Project.
    pub fn from_directory(current_dir: &Path) -> Result<Self, ManifestError> {
        let name = current_dir
            .file_name()
            .and_then(|part| part.to_str())
            .unwrap_or("")
            .to_owned();
        Ok(Self {
            project_dir: current_dir.to_path_buf(),
            file: current_dir.join("distrobox.ini"),
            name,
        })
    }

    /// Finds the project's manifest. Distrobox Assemble owns INI parsing and validation.
    pub fn find(current_dir: &Path) -> Result<Self, ManifestError> {
        let manifest = Self::from_directory(current_dir)?;
        if !manifest.file.is_file() {
            return Err(ManifestError::Missing {
                path: manifest.file.clone(),
            });
        }
        Ok(manifest)
    }

    pub fn project_dir(&self) -> &Path {
        &self.project_dir
    }
    pub fn file(&self) -> &Path {
        &self.file
    }
    pub fn name(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_manifest_and_name_from_project_directory() {
        let m = ProjectManifest::from_directory(Path::new("/work/my-project")).unwrap();
        assert_eq!(m.file(), Path::new("/work/my-project/distrobox.ini"));
        assert_eq!(m.name(), "my-project");
        assert_eq!(m.project_dir(), Path::new("/work/my-project"));
    }

    #[test]
    fn preserves_dots_in_project_names() {
        let manifest = ProjectManifest::from_directory(Path::new("/work/project.test")).unwrap();
        assert_eq!(manifest.name(), "project.test");
        assert_eq!(
            manifest.file(),
            Path::new("/work/project.test/distrobox.ini")
        );
    }
}
