use std::{
    fs, io,
    path::{Path, PathBuf},
};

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

    pub fn with_snapshot_image(&self, image: &str) -> io::Result<String> {
        snapshot_manifest(&fs::read_to_string(&self.file)?, &self.name, image)
    }
}

fn snapshot_manifest(text: &str, name: &str, image: &str) -> io::Result<String> {
    let mut manifest = String::new();
    let mut found = false;
    for line in text.lines() {
        let content = line
            .split_once(" #")
            .map_or(line, |(value, _)| value)
            .trim();
        // Includes can inherit these settings from another section. Remove the
        // source settings before Assemble resolves the includes.
        if let Some((key, _)) = content.split_once('=')
            && matches!(key.trim(), "image" | "clone" | "pull")
        {
            continue;
        }
        manifest.push_str(line);
        manifest.push('\n');
        if content
            .strip_prefix('[')
            .and_then(|section| section.strip_suffix(']'))
            == Some(name)
        {
            if found {
                return Err(io::Error::other(format!(
                    "duplicate [{name}] section in distrobox.ini"
                )));
            }
            found = true;
            manifest.push_str("image=");
            manifest.push_str(image);
            manifest.push('\n');
        }
    }
    if found {
        Ok(manifest)
    } else {
        Err(io::Error::other(format!(
            "distrobox.ini needs a [{name}] section"
        )))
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

    #[test]
    fn keeps_inherited_mounts_and_uses_the_snapshot_image() {
        let text = "[base]\nimage=alpine\npull=true\nvolume=/host:/guest\n[box]\ninclude=base\nclone=other\n";
        let expected = "[base]\nvolume=/host:/guest\n[box]\nimage=snapshot\ninclude=base\n";
        assert_eq!(
            snapshot_manifest(text, "box", "snapshot").unwrap(),
            expected
        );
    }

    #[test]
    fn refuses_duplicate_rollback_sections() {
        let text = "[box]\nimage=alpine\n[box]\nhome=/other\n";
        assert!(snapshot_manifest(text, "box", "snapshot").is_err());
    }
}
