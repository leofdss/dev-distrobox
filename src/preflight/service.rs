use crate::{
    containers::{Backend, BackendSelection, active_status},
    project::Project,
};
use std::{
    ffi::{OsStr, OsString},
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

const CONTAINER_DEVICE_SCRIPT: &str = "if [ ! -e \"$1\" ]; then printf 'missing\\n'; elif detail=$( (exec 3<> \"$1\") 2>&1 ); then printf 'present open ok\\n'; else printf 'present open failed: %s\\n' \"$detail\"; fi";

#[derive(Debug, PartialEq, Eq)]
enum DeviceStatus {
    Missing,
    Accessible,
    OpenFailed(String),
    InspectFailed(String),
}

impl DeviceStatus {
    fn host_description(&self) -> String {
        match self {
            Self::Missing => "missing".to_owned(),
            Self::Accessible => "present, open ok".to_owned(),
            Self::OpenFailed(detail) if detail.is_empty() => "present, open failed".to_owned(),
            Self::OpenFailed(detail) => format!("present, open failed: {detail}"),
            Self::InspectFailed(detail) => format!("cannot inspect: {detail}"),
        }
    }

    fn container_description(&self) -> String {
        match self {
            Self::Missing => "missing (container cannot see this path)".to_owned(),
            Self::Accessible => "present, open ok".to_owned(),
            Self::OpenFailed(detail) if detail.is_empty() => "present, open failed".to_owned(),
            Self::OpenFailed(detail) => format!("present, open failed: {detail}"),
            Self::InspectFailed(detail) => format!("cannot inspect: {detail}"),
        }
    }

    fn is_accessible(&self) -> bool {
        matches!(self, Self::Accessible)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContainerProbe {
    Running,
    Missing,
    Stopped,
    Unknown,
    Unavailable,
}

pub fn run(
    selection: BackendSelection,
    manifest: Option<&Path>,
    project: &Project,
    backend: Backend,
    devices: &[OsString],
) -> io::Result<ExitCode> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{}", selection.describe(manifest))?;
    let mut ok = true;

    let engine = match backend.engine() {
        Ok(engine) => {
            writeln!(stdout, "engine: {engine}")?;
            Some(engine)
        }
        Err(error) => {
            writeln!(stdout, "engine: unknown")?;
            writeln!(stdout, "engine access: failed")?;
            writeln!(stdout, "engine error: {error}")?;
            ok = false;
            None
        }
    };

    let container = probe_container(&mut stdout, backend, project, engine, &mut ok)?;
    for device in devices {
        let path = Path::new(device);
        let host = host_device_status(path);
        let (container_description, container_ok) = match container {
            ContainerProbe::Running => {
                match container_device_status(backend, project.name(), device) {
                    Ok(status) => {
                        let accessible = status.is_accessible();
                        (status.container_description(), accessible)
                    }
                    Err(error) => (format!("check failed: {error}"), false),
                }
            }
            ContainerProbe::Missing => ("not checked (container is missing)".to_owned(), false),
            ContainerProbe::Stopped => ("not checked (container is not running)".to_owned(), false),
            ContainerProbe::Unknown => (
                "not checked (container state is unrecognized)".to_owned(),
                false,
            ),
            ContainerProbe::Unavailable => ("unknown (engine access failed)".to_owned(), false),
        };
        writeln!(
            stdout,
            "device {}: host {}; container {container_description}",
            path.display(),
            host.host_description()
        )?;
        if !host.is_accessible() || !container_ok {
            ok = false;
        }
    }

    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn probe_container(
    stdout: &mut impl Write,
    backend: Backend,
    project: &Project,
    engine: Option<&str>,
    ok: &mut bool,
) -> io::Result<ContainerProbe> {
    let name = project.name();
    let Some(engine) = engine else {
        writeln!(stdout, "container {name}: unknown")?;
        return Ok(ContainerProbe::Unavailable);
    };
    match backend.container_status(name) {
        Ok(Some(status)) => {
            writeln!(stdout, "engine access ({engine}): ok")?;
            writeln!(stdout, "container {name}: {status}")?;
            match active_status(&status) {
                Ok(true) => Ok(ContainerProbe::Running),
                Ok(false) => {
                    *ok = false;
                    Ok(ContainerProbe::Stopped)
                }
                Err(_) => {
                    *ok = false;
                    Ok(ContainerProbe::Unknown)
                }
            }
        }
        Ok(None) => {
            writeln!(stdout, "engine access ({engine}): ok")?;
            writeln!(stdout, "container {name}: missing")?;
            *ok = false;
            Ok(ContainerProbe::Missing)
        }
        Err(error) => {
            writeln!(stdout, "engine access ({engine}): failed")?;
            writeln!(stdout, "engine error: {error}")?;
            writeln!(stdout, "container {name}: unknown")?;
            *ok = false;
            Ok(ContainerProbe::Unavailable)
        }
    }
}

fn host_device_status(path: &Path) -> DeviceStatus {
    match fs::metadata(path) {
        Ok(_) => match OpenOptions::new().read(true).write(true).open(path) {
            Ok(_) => DeviceStatus::Accessible,
            Err(error) => DeviceStatus::OpenFailed(error.to_string()),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => DeviceStatus::Missing,
        Err(error) => DeviceStatus::InspectFailed(error.to_string()),
    }
}

fn container_device_status(
    backend: Backend,
    name: &str,
    device: &OsStr,
) -> io::Result<DeviceStatus> {
    let command = [
        OsString::from("sh"),
        OsString::from("-c"),
        OsString::from(CONTAINER_DEVICE_SCRIPT),
        OsString::from("devdistrobox"),
        device.to_owned(),
    ];
    let output = backend.capture_command(name, &command, "container device access check")?;
    parse_container_device_result(&output)
}

fn parse_container_device_result(output: &str) -> io::Result<DeviceStatus> {
    let line = output.lines().next().unwrap_or("").trim();
    if line == "missing" {
        return Ok(DeviceStatus::Missing);
    }
    if line == "present open ok" {
        return Ok(DeviceStatus::Accessible);
    }
    if line == "present open failed" {
        return Ok(DeviceStatus::OpenFailed(String::new()));
    }
    if let Some(detail) = line.strip_prefix("present open failed: ") {
        return Ok(DeviceStatus::OpenFailed(detail.trim().to_owned()));
    }
    Err(io::Error::other(
        "container device probe returned unexpected output",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_container_device_outcomes_separately() {
        assert_eq!(
            parse_container_device_result("present open ok\n").unwrap(),
            DeviceStatus::Accessible
        );
        assert_eq!(
            parse_container_device_result("present open failed: Permission denied\n").unwrap(),
            DeviceStatus::OpenFailed("Permission denied".to_owned())
        );
        assert_eq!(
            parse_container_device_result("missing\n").unwrap(),
            DeviceStatus::Missing
        );
        assert!(parse_container_device_result("unexpected\n").is_err());
    }

    #[test]
    fn describes_missing_and_uninspectable_paths_clearly() {
        assert_eq!(
            DeviceStatus::Missing.container_description(),
            "missing (container cannot see this path)"
        );
        assert_eq!(
            DeviceStatus::InspectFailed("permission denied".to_owned()).host_description(),
            "cannot inspect: permission denied"
        );
    }
}
