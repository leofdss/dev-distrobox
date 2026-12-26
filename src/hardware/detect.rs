use super::{
    model::{
        Accelerators, DEV_ACCEL, DEV_DRI, DEV_KFD, GpuFact, GpuVendor, HardwareFacts, NpuVendor,
    },
    plan,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

const DRM_CLASS: &str = "/sys/class/drm";
const ACCEL_CLASS: &str = "/sys/class/accel";

pub fn detect() -> Accelerators {
    let facts = HardwareFacts {
        gpus: detected_gpus(Path::new(DRM_CLASS)),
        npus: detected_npus(Path::new(ACCEL_CLASS)),
        dev_dri: path_exists(Path::new(DEV_DRI)),
        dev_kfd: path_exists(Path::new(DEV_KFD)),
        dev_accel: path_exists(Path::new(DEV_ACCEL)),
        nvidia_devices: path_exists(Path::new("/dev/nvidiactl"))
            || path_exists(Path::new("/sys/module/nvidia")),
    };
    plan::plan(&facts)
}

fn detected_gpus(directory: &Path) -> Vec<GpuFact> {
    indexed_entries(directory, "card")
        .into_iter()
        .filter_map(|entry| {
            let vendor = gpu_vendor(read_hex_id(&entry.join("device/vendor"))?);
            let driver = fs::read_link(entry.join("device/driver"))
                .ok()
                .and_then(|path| path.file_name()?.to_str().map(str::to_owned));
            Some(GpuFact { vendor, driver })
        })
        .collect()
}

fn gpu_vendor(id: u32) -> GpuVendor {
    match id {
        0x8086 => GpuVendor::Intel,
        0x1002 => GpuVendor::Amd,
        0x10de => GpuVendor::Nvidia,
        _ => GpuVendor::Other,
    }
}

fn detected_npus(directory: &Path) -> Vec<NpuVendor> {
    indexed_entries(directory, "accel")
        .into_iter()
        .map(|entry| {
            let driver = fs::read_link(entry.join("device/driver"))
                .ok()
                .and_then(|path| path.file_name()?.to_str().map(str::to_owned));
            npu_vendor(driver.as_deref(), read_hex_id(&entry.join("device/vendor")))
        })
        .collect()
}

fn npu_vendor(driver: Option<&str>, vendor: Option<u32>) -> NpuVendor {
    match (driver, vendor) {
        (Some("intel_vpu"), _) | (_, Some(0x8086)) => NpuVendor::Intel,
        // AMD NPU PCI devices use the AMD vendor ID 0x1022; some firmware
        // reports the graphics vendor ID 0x1002.
        (Some("amdxdna"), _) | (_, Some(0x1002)) | (_, Some(0x1022)) => NpuVendor::Amd,
        _ => NpuVendor::Other,
    }
}

fn indexed_entries(directory: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| indexed_name(name, prefix))
        })
        .collect();
    paths.sort();
    paths
}

fn indexed_name(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
}

fn read_hex_id(path: &Path) -> Option<u32> {
    parse_hex_id(&fs::read_to_string(path).ok()?)
}

fn parse_hex_id(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    u32::from_str_radix(digits, 16).ok()
}

fn path_exists(path: &Path) -> bool {
    fs::metadata(path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sysfs_hex_vendor_ids() {
        assert_eq!(parse_hex_id("0x8086\n"), Some(0x8086));
        assert_eq!(parse_hex_id("0X10DE"), Some(0x10de));
        assert_eq!(parse_hex_id("1002\n"), Some(0x1002));
        assert_eq!(parse_hex_id("unknown"), None);
    }

    #[test]
    fn classifies_npus_by_driver_or_vendor() {
        assert_eq!(npu_vendor(Some("intel_vpu"), None), NpuVendor::Intel);
        assert_eq!(npu_vendor(None, Some(0x8086)), NpuVendor::Intel);
        assert_eq!(npu_vendor(Some("amdxdna"), None), NpuVendor::Amd);
        assert_eq!(npu_vendor(None, Some(0x1022)), NpuVendor::Amd);
        assert_eq!(npu_vendor(None, Some(0x1002)), NpuVendor::Amd);
        assert_eq!(npu_vendor(Some("other"), None), NpuVendor::Other);
    }
}
