use crate::hardware::Accelerators;
use std::{fs, io, path::Path};

// A comment keeps generated manifests usable directly with Distrobox Assemble.
pub(crate) const BACKEND_HEADER: &str = "# devdistrobox backend: ";

pub(super) fn default_manifest(name: &str, accelerators: &Accelerators) -> String {
    let mut manifest = format!(
        "{BACKEND_HEADER}distrobox\n[{name}]\nimage=mcr.microsoft.com/devcontainers/base:ubuntu26.04\n"
    );
    if let Some(summary) = accelerators.summary() {
        manifest.push_str(&format!("# Detected accelerators: {summary}.\n"));
    }
    if accelerators.requires_nvidia_integration() {
        // Distrobox's --nvidia support binds host NVIDIA user-space drivers
        // into the container without needing a CDI setup.
        manifest.push_str("nvidia=true\n");
    }
    let devices = accelerators.mapped_devices();
    if !devices.is_empty() {
        manifest.push_str("additional_flags=\"");
        for (index, device) in devices.iter().enumerate() {
            if index > 0 {
                manifest.push(' ');
            }
            manifest.push_str("--device ");
            manifest.push_str(device);
        }
        manifest.push_str("\"\n");
    }
    manifest
}

pub fn with_snapshot_image(file: &Path, name: &str, image: &str) -> io::Result<String> {
    let text = fs::read_to_string(file).map_err(|error| {
        io::Error::new(error.kind(), format!("reading {}: {error}", file.display()))
    })?;
    snapshot_manifest(&text, name, image)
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

    const DISTROBOX_HEADER: &str = "# devdistrobox backend: distrobox\n[project]\nimage=mcr.microsoft.com/devcontainers/base:ubuntu26.04\n";

    #[test]
    fn manifest_defaults_to_ubuntu_26_04() {
        assert_eq!(
            default_manifest("project", &Accelerators::default()),
            DISTROBOX_HEADER
        );
    }

    #[test]
    fn manifest_maps_detected_intel_gpu_and_npu() {
        let accelerators = Accelerators {
            intel_gpu: true,
            intel_npu: true,
            map_dri: true,
            map_accel: true,
            ..Accelerators::default()
        };
        assert_eq!(
            default_manifest("project", &accelerators),
            format!(
                "{DISTROBOX_HEADER}# Detected accelerators: Intel GPU, Intel NPU.\nadditional_flags=\"--device /dev/dri --device /dev/accel\"\n"
            )
        );
    }

    #[test]
    fn manifest_maps_amd_compute_device() {
        let accelerators = Accelerators {
            amd_gpu: true,
            map_dri: true,
            map_kfd: true,
            ..Accelerators::default()
        };
        let manifest = default_manifest("project", &accelerators);
        assert!(manifest.contains("additional_flags=\"--device /dev/dri --device /dev/kfd\"\n"));
    }

    #[test]
    fn manifest_uses_nvidia_integration_without_drm_device() {
        let accelerators = Accelerators {
            nvidia_gpu: true,
            nvidia_integration: true,
            ..Accelerators::default()
        };
        assert_eq!(
            default_manifest("project", &accelerators),
            format!("{DISTROBOX_HEADER}# Detected accelerators: NVIDIA GPU.\nnvidia=true\n")
        );
    }

    #[test]
    fn manifest_combines_nvidia_with_other_accelerators() {
        let accelerators = Accelerators {
            intel_gpu: true,
            nvidia_gpu: true,
            intel_npu: true,
            map_dri: true,
            map_accel: true,
            nvidia_integration: true,
            ..Accelerators::default()
        };
        let manifest = default_manifest("project", &accelerators);
        assert!(
            manifest.contains(
                "# Detected accelerators: Intel GPU, NVIDIA GPU, Intel NPU.\nnvidia=true\n"
            )
        );
        assert!(manifest.contains("additional_flags=\"--device /dev/dri --device /dev/accel\"\n"));
    }

    #[test]
    fn manifest_maps_nouveau_through_drm() {
        let accelerators = Accelerators {
            nvidia_gpu: true,
            map_dri: true,
            ..Accelerators::default()
        };
        assert_eq!(
            default_manifest("project", &accelerators),
            format!(
                "{DISTROBOX_HEADER}# Detected accelerators: NVIDIA GPU.\nadditional_flags=\"--device /dev/dri\"\n"
            )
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
