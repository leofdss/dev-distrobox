use crate::project::Project;
use std::{fs, io};

pub(super) fn read_image(project: &Project) -> io::Result<String> {
    let file = project.manifest_file();
    let manifest = fs::read_to_string(&file)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", file.display())))?;
    image_from_manifest(&manifest, project.name()).map(str::to_owned)
}

fn image_from_manifest<'a>(manifest: &'a str, name: &str) -> io::Result<&'a str> {
    let mut in_project = false;
    let mut found = false;
    let mut image = None;
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            in_project = section == name;
            if in_project && found {
                return Err(io::Error::other(format!(
                    "duplicate [{name}] section in distrobox.ini"
                )));
            }
            found |= in_project;
        } else if in_project {
            let value = line
                .split_once('=')
                .filter(|(key, _)| key.trim() == "image")
                .map(|(_, value)| value.trim())
                .ok_or_else(|| {
                    io::Error::other(format!(
                        "Toolbx only supports the image setting in [{name}]"
                    ))
                })?;
            if image.replace(value.trim_matches(['"', '\''])).is_some() {
                return Err(io::Error::other(format!(
                    "duplicate image setting in [{name}]"
                )));
            }
        }
    }
    image.filter(|reference| valid_image(reference)).ok_or_else(|| {
        io::Error::other(format!(
            "Toolbx requires a registry-qualified image or localhost image in [{name}] in distrobox.ini"
        ))
    })
}

fn valid_image(reference: &str) -> bool {
    let Some((registry, repository)) = reference.split_once('/') else {
        return false;
    };
    (registry == "localhost" || registry.contains(['.', ':']))
        && registry.starts_with(|c: char| c.is_ascii_alphanumeric())
        && repository.starts_with(|c: char| c.is_ascii_alphanumeric())
        && reference
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:/@-".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_image_from_the_named_section() {
        let manifest =
            "[other]\nimage=other\n[project]\nimage=\"quay.io/example/ubuntu:24.04\" # comment\n";
        assert_eq!(
            image_from_manifest(manifest, "project").unwrap(),
            "quay.io/example/ubuntu:24.04"
        );
    }

    #[test]
    fn refuses_distrobox_settings_in_a_toolbx_manifest() {
        let manifest = "[project]\nimage=localhost/ubuntu\nhome=/separate-home\n";
        assert!(
            image_from_manifest(manifest, "project")
                .unwrap_err()
                .to_string()
                .contains("only supports the image setting")
        );
    }
}
