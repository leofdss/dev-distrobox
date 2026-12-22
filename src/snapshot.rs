use crate::project::Project;
use std::{
    fmt::Write,
    io,
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Stdio},
};

pub fn save(project: &Project) -> io::Result<String> {
    let engine = detect_engine()?;
    let label = format!("LABEL {}", project_label(project.directory()));
    let result = capture(
        Command::new(engine)
            .args(["container", "commit", "--pause=true", "--change"])
            .arg(label)
            .arg(project.name()),
        "container commit",
    )?;
    Ok(image_key(result.trim())?.to_owned())
}

pub fn list(project: &Project) -> io::Result<Vec<String>> {
    let engine = detect_engine()?;
    let filter = format!("label={}", project_label(project.directory()));
    let result = capture(
        Command::new(engine)
            .args(["image", "list", "--all", "--no-trunc", "--filter"])
            .arg(filter)
            .args(["--format", "{{.ID}}"]),
        "image list",
    )?;
    let mut keys = result
        .lines()
        .map(|line| image_key(line.trim()).map(str::to_owned))
        .collect::<io::Result<Vec<_>>>()?;
    keys.sort_unstable();
    keys.dedup();
    Ok(keys)
}

fn detect_engine() -> io::Result<&'static str> {
    // Let Distrobox resolve its config files and environment before invoking an engine.
    let command = capture(
        Command::new("distrobox").env("DBX_VERBOSE", "false").args([
            "create",
            "--dry-run",
            "--yes",
            "--name",
            "devdistrobox-engine-probe",
            "--image",
            "localhost/devdistrobox-engine-probe",
        ]),
        "distrobox engine detection",
    )?;
    let mut words = command.split_whitespace();
    match (words.next(), words.next()) {
        (Some("podman"), Some("create")) => Ok("podman"),
        (Some("docker"), Some("create")) => Ok("docker"),
        _ => Err(io::Error::other(
            "snapshots require Distrobox with Podman or Docker",
        )),
    }
}

fn capture(command: &mut Command, operation: &str) -> io::Result<String> {
    let output = command
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!("{operation} failed")));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| io::Error::other(format!("{operation} returned invalid UTF-8")))
}

fn project_label(directory: &Path) -> String {
    // A byte encoding preserves canonical paths with non-UTF-8 components.
    let mut label = String::from("io.devdistrobox.snapshot.project=");
    for byte in directory.as_os_str().as_bytes() {
        write!(&mut label, "{byte:02x}").expect("writing to a String cannot fail");
    }
    label
}

fn image_key(image_id: &str) -> io::Result<&str> {
    let key = image_id.strip_prefix("sha256:").unwrap_or(image_id);
    if key.len() == 64
        && key
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Ok(key);
    }
    Err(io::Error::other(
        "container engine returned an invalid snapshot image ID",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn accepts_a_full_engine_image_id() {
        let key = "0123456789abcdef".repeat(4);
        assert_eq!(image_key(&format!("sha256:{key}")).unwrap(), key);
        assert_eq!(image_key(&key).unwrap(), key);
    }

    #[test]
    fn rejects_a_short_engine_image_id() {
        assert!(image_key("sha256:0123456789ab").is_err());
    }

    #[test]
    fn preserves_non_utf8_project_path_in_label() {
        let directory = Path::new(OsStr::from_bytes(b"/p-\xff/box"));
        assert_eq!(
            project_label(directory),
            "io.devdistrobox.snapshot.project=2f702dff2f626f78"
        );
    }
}
