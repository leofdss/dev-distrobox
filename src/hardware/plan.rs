use super::model::{Accelerators, GpuVendor, HardwareFacts, NpuVendor};

pub(super) fn plan(facts: &HardwareFacts) -> Accelerators {
    let mut intel_gpu = false;
    let mut amd_gpu = false;
    let mut nvidia_gpu = false;
    let mut other_gpu = false;
    let mut nvidia_drm = false;
    let mut nvidia_integration = false;

    for gpu in &facts.gpus {
        match gpu.vendor {
            GpuVendor::Intel => intel_gpu = true,
            GpuVendor::Amd => amd_gpu = true,
            GpuVendor::Nvidia => {
                nvidia_gpu = true;
                if gpu.driver.as_deref() == Some("nouveau") {
                    // Nouveau uses Mesa and normal DRM access, not the
                    // proprietary driver integration.
                    nvidia_drm = true;
                } else {
                    nvidia_integration = true;
                }
            }
            GpuVendor::Other => other_gpu = true,
        }
    }

    if facts.gpus.is_empty() {
        if facts.dev_kfd {
            amd_gpu = true;
        } else if facts.dev_dri && !facts.nvidia_devices {
            other_gpu = true;
        }
    }
    if facts.nvidia_devices {
        nvidia_gpu = true;
        nvidia_integration = true;
    }

    let mut intel_npu = false;
    let mut amd_npu = false;
    let mut other_npu = false;
    for npu in &facts.npus {
        match npu {
            NpuVendor::Intel => intel_npu = true,
            NpuVendor::Amd => amd_npu = true,
            NpuVendor::Other => other_npu = true,
        }
    }
    if facts.npus.is_empty() && facts.dev_accel {
        other_npu = true;
    }

    Accelerators {
        intel_gpu,
        amd_gpu,
        nvidia_gpu,
        other_gpu,
        intel_npu,
        amd_npu,
        other_npu,
        map_dri: facts.dev_dri && (intel_gpu || amd_gpu || other_gpu || nvidia_drm),
        map_kfd: facts.dev_kfd && amd_gpu,
        map_accel: facts.dev_accel && (intel_npu || amd_npu || other_npu),
        nvidia_integration,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::model::GpuFact;

    fn gpu(vendor: GpuVendor, driver: &str) -> GpuFact {
        GpuFact {
            vendor,
            driver: Some(driver.to_owned()),
        }
    }

    fn facts(gpus: Vec<GpuFact>, npus: Vec<NpuVendor>) -> HardwareFacts {
        let has_npus = !npus.is_empty();
        HardwareFacts {
            gpus,
            npus,
            dev_dri: true,
            dev_kfd: false,
            dev_accel: has_npus,
            nvidia_devices: false,
        }
    }

    #[test]
    fn maps_intel_gpu_and_npu_devices() {
        let accelerators = plan(&facts(
            vec![gpu(GpuVendor::Intel, "xe")],
            vec![NpuVendor::Intel],
        ));
        assert_eq!(
            accelerators.summary().as_deref(),
            Some("Intel GPU, Intel NPU")
        );
        assert_eq!(accelerators.mapped_devices(), ["/dev/dri", "/dev/accel"]);
        assert!(!accelerators.requires_nvidia_integration());
    }

    #[test]
    fn maps_amd_compute_and_accelerator_nodes() {
        let mut input = facts(vec![gpu(GpuVendor::Amd, "amdgpu")], vec![NpuVendor::Amd]);
        input.dev_kfd = true;
        let accelerators = plan(&input);
        assert_eq!(accelerators.summary().as_deref(), Some("AMD GPU, AMD NPU"));
        assert_eq!(
            accelerators.mapped_devices(),
            ["/dev/dri", "/dev/kfd", "/dev/accel"]
        );
    }

    #[test]
    fn uses_distrobox_nvidia_integration_for_proprietary_driver() {
        let accelerators = plan(&facts(vec![gpu(GpuVendor::Nvidia, "nvidia")], Vec::new()));
        assert_eq!(accelerators.summary().as_deref(), Some("NVIDIA GPU"));
        assert!(accelerators.requires_nvidia_integration());
        assert!(accelerators.mapped_devices().is_empty());
    }

    #[test]
    fn maps_nouveau_through_drm_instead_of_nvidia_integration() {
        let accelerators = plan(&facts(vec![gpu(GpuVendor::Nvidia, "nouveau")], Vec::new()));
        assert_eq!(accelerators.summary().as_deref(), Some("NVIDIA GPU"));
        assert!(!accelerators.requires_nvidia_integration());
        assert_eq!(accelerators.mapped_devices(), ["/dev/dri"]);
    }

    #[test]
    fn combines_nvidia_integration_with_other_devices() {
        let accelerators = plan(&facts(
            vec![
                gpu(GpuVendor::Intel, "xe"),
                gpu(GpuVendor::Nvidia, "nvidia"),
            ],
            vec![NpuVendor::Intel],
        ));
        assert!(accelerators.requires_nvidia_integration());
        assert_eq!(accelerators.mapped_devices(), ["/dev/dri", "/dev/accel"]);
    }

    #[test]
    fn reports_no_accelerators_without_hardware() {
        let accelerators = plan(&HardwareFacts::default());
        assert_eq!(accelerators.summary(), None);
        assert!(!accelerators.requires_nvidia_integration());
        assert!(accelerators.mapped_devices().is_empty());
    }

    #[test]
    fn detects_nvidia_devices_when_drm_classes_are_unavailable() {
        let input = HardwareFacts {
            nvidia_devices: true,
            ..HardwareFacts::default()
        };
        let accelerators = plan(&input);
        assert_eq!(accelerators.summary().as_deref(), Some("NVIDIA GPU"));
        assert!(accelerators.requires_nvidia_integration());
        assert!(accelerators.mapped_devices().is_empty());
    }

    #[test]
    fn falls_back_to_present_device_paths_without_sysfs_facts() {
        let input = HardwareFacts {
            dev_dri: true,
            dev_accel: true,
            ..HardwareFacts::default()
        };
        let accelerators = plan(&input);
        assert_eq!(accelerators.summary().as_deref(), Some("GPU, NPU"));
        assert_eq!(accelerators.mapped_devices(), ["/dev/dri", "/dev/accel"]);
    }

    #[test]
    fn omits_device_flags_for_missing_paths() {
        let mut input = facts(vec![gpu(GpuVendor::Intel, "xe")], vec![NpuVendor::Intel]);
        input.dev_dri = false;
        input.dev_accel = false;
        let accelerators = plan(&input);
        assert_eq!(
            accelerators.summary().as_deref(),
            Some("Intel GPU, Intel NPU")
        );
        assert!(accelerators.mapped_devices().is_empty());
    }
}
