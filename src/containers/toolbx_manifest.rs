use super::Backend;
use crate::{hardware::Accelerators, project::Project};
use std::{fs, io, path::Path};

pub(super) fn default_manifest(accelerators: &Accelerators) -> String {
    // Toolbx bind-mounts host /dev and handles NVIDIA userspace drivers itself,
    // so its manifest only needs the image.
    let mut manifest = String::new();
    if let Some(summary) = accelerators.summary() {
        manifest.push_str(&format!("# Detected accelerators: {summary}.\n"));
        manifest.push_str(
            "# Toolbx exposes host devices through /dev; no manifest flags are needed.\n",
        );
        if accelerators.requires_nvidia_integration() {
            manifest
                .push_str("# Toolbx integrates host NVIDIA drivers automatically (0.0.99.6+).\n");
        }
    }
    manifest.push_str("[general]\nimage = \"quay.io/toolbx/ubuntu-toolbox:26.04\"\n");
    manifest
}

pub(super) fn read_image(project: &Project) -> io::Result<String> {
    let file = project.manifest_file(Backend::Toolbx);
    match fs::read_to_string(&file) {
        Ok(manifest) => image_from_config(&manifest).map_err(|error| manifest_error(&file, error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let legacy_file = project.manifest_file(Backend::Distrobox);
            match fs::read_to_string(&legacy_file) {
                Ok(legacy) => image_from_legacy_manifest(&legacy, project.name())
                    .map(str::to_owned)
                    .map_err(|error| manifest_error(&legacy_file, error)),
                Err(legacy_error) if legacy_error.kind() == io::ErrorKind::NotFound => {
                    Err(manifest_error(&file, error))
                }
                Err(legacy_error) => Err(manifest_error(&legacy_file, legacy_error)),
            }
        }
        Err(error) => Err(manifest_error(&file, error)),
    }
}

fn manifest_error(file: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", file.display()))
}

fn image_from_config(manifest: &str) -> io::Result<String> {
    let config = manifest.parse::<toml::Table>().map_err(io::Error::other)?;
    let general = config
        .get("general")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| io::Error::other("Toolbx configuration needs a [general] table"))?;
    if config.len() != 1 || general.keys().any(|key| key != "image") {
        return Err(io::Error::other(
            "box supports only [general] image in toolbox.conf",
        ));
    }
    general
        .get("image")
        .and_then(toml::Value::as_str)
        .filter(|image| valid_image(image))
        .map(str::to_owned)
        .ok_or_else(|| {
            io::Error::other("set [general] image to a registry-qualified or localhost image")
        })
}

fn image_from_legacy_manifest<'a>(manifest: &'a str, name: &str) -> io::Result<&'a str> {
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
    fn manifest_defaults_to_ubuntu_26_04() {
        assert_eq!(
            default_manifest(&Accelerators::default()),
            "[general]\nimage = \"quay.io/toolbx/ubuntu-toolbox:26.04\"\n"
        );
    }

    #[test]
    fn manifest_documents_intel_accelerators_without_flags() {
        let accelerators = Accelerators {
            intel_gpu: true,
            intel_npu: true,
            map_dri: true,
            map_accel: true,
            ..Accelerators::default()
        };
        assert_eq!(
            default_manifest(&accelerators),
            "# Detected accelerators: Intel GPU, Intel NPU.\n# Toolbx exposes host devices through /dev; no manifest flags are needed.\n[general]\nimage = \"quay.io/toolbx/ubuntu-toolbox:26.04\"\n"
        );
    }

    #[test]
    fn manifest_documents_nvidia_integration_without_flags() {
        let accelerators = Accelerators {
            nvidia_gpu: true,
            nvidia_integration: true,
            ..Accelerators::default()
        };
        assert_eq!(
            default_manifest(&accelerators),
            "# Detected accelerators: NVIDIA GPU.\n# Toolbx exposes host devices through /dev; no manifest flags are needed.\n# Toolbx integrates host NVIDIA drivers automatically (0.0.99.6+).\n[general]\nimage = \"quay.io/toolbx/ubuntu-toolbox:26.04\"\n"
        );
    }

    #[test]
    fn reads_an_image_from_standard_toolbx_toml() {
        let config = "[general] # Toolbx settings\nimage = 'quay.io/example/ubuntu:24.04'\n";
        assert_eq!(
            image_from_config(config).unwrap(),
            "quay.io/example/ubuntu:24.04"
        );
    }

    #[test]
    fn rejects_duplicate_images_in_toolbx_toml() {
        let config = "[general]\nimage = 'localhost/one'\nimage = 'localhost/two'\n";
        assert!(image_from_config(config).is_err());
    }

    #[test]
    fn reads_image_from_the_named_section() {
        let manifest =
            "[other]\nimage=other\n[project]\nimage=\"quay.io/example/ubuntu:24.04\" # comment\n";
        assert_eq!(
            image_from_legacy_manifest(manifest, "project").unwrap(),
            "quay.io/example/ubuntu:24.04"
        );
    }

    #[test]
    fn refuses_distrobox_settings_in_a_toolbx_manifest() {
        let manifest = "[project]\nimage=localhost/ubuntu\nhome=/separate-home\n";
        assert!(
            image_from_legacy_manifest(manifest, "project")
                .unwrap_err()
                .to_string()
                .contains("only supports the image setting")
        );
    }
}
