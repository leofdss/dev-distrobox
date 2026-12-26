pub(super) const DEV_DRI: &str = "/dev/dri";
pub(super) const DEV_KFD: &str = "/dev/kfd";
pub(super) const DEV_ACCEL: &str = "/dev/accel";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum GpuVendor {
    Intel,
    Amd,
    Nvidia,
    Other,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct GpuFact {
    pub(super) vendor: GpuVendor,
    pub(super) driver: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum NpuVendor {
    Intel,
    Amd,
    Other,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct HardwareFacts {
    pub(super) gpus: Vec<GpuFact>,
    pub(super) npus: Vec<NpuVendor>,
    pub(super) dev_dri: bool,
    pub(super) dev_kfd: bool,
    pub(super) dev_accel: bool,
    pub(super) nvidia_devices: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Accelerators {
    pub(crate) intel_gpu: bool,
    pub(crate) amd_gpu: bool,
    pub(crate) nvidia_gpu: bool,
    pub(crate) other_gpu: bool,
    pub(crate) intel_npu: bool,
    pub(crate) amd_npu: bool,
    pub(crate) other_npu: bool,
    pub(crate) map_dri: bool,
    pub(crate) map_kfd: bool,
    pub(crate) map_accel: bool,
    pub(crate) nvidia_integration: bool,
}

impl Accelerators {
    pub fn summary(&self) -> Option<String> {
        let mut names = Vec::new();
        if self.intel_gpu {
            names.push("Intel GPU");
        }
        if self.amd_gpu {
            names.push("AMD GPU");
        }
        if self.nvidia_gpu {
            names.push("NVIDIA GPU");
        }
        if self.other_gpu {
            names.push("GPU");
        }
        if self.intel_npu {
            names.push("Intel NPU");
        }
        if self.amd_npu {
            names.push("AMD NPU");
        }
        if self.other_npu {
            names.push("NPU");
        }
        (!names.is_empty()).then(|| names.join(", "))
    }

    pub fn requires_nvidia_integration(&self) -> bool {
        self.nvidia_integration
    }

    // Only map paths that exist now: container creation fails for a missing
    // device path. NVIDIA keeps its own integration instead of a DRM device.
    pub fn mapped_devices(&self) -> Vec<&'static str> {
        let mut devices = Vec::new();
        if self.map_dri {
            devices.push(DEV_DRI);
        }
        if self.map_kfd {
            devices.push(DEV_KFD);
        }
        if self.map_accel {
            devices.push(DEV_ACCEL);
        }
        devices
    }
}
