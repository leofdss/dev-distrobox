use std::{
    ffi::OsString,
    io::{self, Write},
    os::fd::AsFd,
    path::Path,
    process::{Command, ExitStatus, Stdio},
};

pub fn exists(name: &str) -> io::Result<bool> {
    Ok(state(name)?.is_some())
}

pub fn state(name: &str) -> io::Result<Option<String>> {
    let output = Command::new("distrobox")
        .args(["list", "--no-color"])
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("distrobox list failed"));
    }
    let listing = std::str::from_utf8(&output.stdout)
        .map_err(|_| io::Error::other("distrobox list returned invalid UTF-8"))?;
    Ok(find_status(listing, name)?.map(str::to_owned))
}

fn find_status<'a>(listing: &'a str, name: &str) -> io::Result<Option<&'a str>> {
    let mut lines = listing.lines().filter(|line| !line.trim().is_empty());
    let header = lines
        .next()
        .ok_or_else(|| io::Error::other("missing distrobox list header"))?;
    if header.split('|').map(str::trim).collect::<Vec<_>>() != ["ID", "NAME", "STATUS", "IMAGE"] {
        return Err(io::Error::other("unrecognized distrobox list format"));
    }
    let mut found = None;
    for line in lines {
        let fields: Vec<_> = line.split('|').map(str::trim).collect();
        if fields.len() != 4 || fields[1].is_empty() {
            return Err(io::Error::other("unrecognized distrobox list row"));
        }
        if fields[1] == name && found.is_none() {
            found = Some(fields[2]);
        }
    }
    Ok(found)
}

pub fn assemble(manifest: &Path, name: &str) -> io::Result<()> {
    // Keep progress messages out of the stdout of a command run after creation.
    let diagnostics = io::stderr().as_fd().try_clone_to_owned()?;
    let status = Command::new("distrobox")
        .args(["assemble", "create", "--file"])
        .arg(manifest)
        .args(["--name", name])
        .stdout(Stdio::from(diagnostics))
        .status()?;
    if !status.success() {
        return Err(io::Error::other("distrobox assemble create failed"));
    }
    if !exists(name)? {
        return Err(io::Error::other(
            "distrobox assemble succeeded without creating the project container",
        ));
    }
    Ok(())
}

pub fn assemble_snapshot(
    manifest: &str,
    name: &str,
    engine: &str,
    image: &str,
    dry_run: bool,
) -> io::Result<()> {
    let mut command = Command::new("distrobox");
    command
        .env("DBX_CONTAINER_MANAGER", engine)
        .env("DBX_CONTAINER_ALWAYS_PULL", "0")
        .args(["assemble", "create", "--file", "/dev/stdin", "--name", name])
        .stdin(Stdio::piped());
    if dry_run {
        command.arg("--dry-run").stdout(Stdio::piped());
    }
    let mut child = command.spawn()?;
    // Assemble copies /dev/stdin before parsing it. Close the pipe before waiting.
    let written = child
        .stdin
        .take()
        .expect("child stdin was configured as a pipe")
        .write_all(manifest.as_bytes());
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            "distrobox assemble failed for the snapshot manifest",
        ));
    }
    written?;
    if dry_run {
        let plan = std::str::from_utf8(&output.stdout)
            .map_err(|_| io::Error::other("distrobox returned an invalid snapshot create plan"))?;
        if !plan
            .lines()
            .any(|line| line.split_whitespace().eq([engine, "create"]))
            || !plan.lines().any(|line| line.trim() == image)
        {
            return Err(io::Error::other(
                "distrobox did not plan to create a container from the local snapshot image",
            ));
        }
    } else if !exists(name)? {
        return Err(io::Error::other(
            "distrobox assemble did not recreate the project container",
        ));
    }
    Ok(())
}

pub fn enter(name: &str, command: Option<&[std::ffi::OsString]>) -> io::Result<ExitStatus> {
    enter_command(name, command).status()
}

pub fn workspace_user(name: &str, directory: &Path) -> io::Result<String> {
    let command = [
        OsString::from("sh"),
        OsString::from("-c"),
        OsString::from(
            "test \"$(id -u)\" -ne 0 && test -d \"$1\" && test -w \"$1\" && test -x \"$1\" && id -un",
        ),
        OsString::from("devdistrobox"),
        directory.as_os_str().to_owned(),
    ];
    let output = capture(
        &mut enter_command(name, Some(&command)),
        "Distrobox check for a non-root user with write access to the project",
    )?;
    let user = output.trim();
    if user.is_empty() || user.chars().any(char::is_whitespace) || user == "root" {
        return Err(io::Error::other(
            "Distrobox returned an invalid workspace user",
        ));
    }
    Ok(user.to_owned())
}

pub fn selected_engine() -> io::Result<&'static str> {
    // Let Distrobox resolve its config files and environment.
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
    let words = command.lines().next().unwrap_or("").split_whitespace();
    let engine = words
        .clone()
        .zip(words.skip(1))
        .find_map(|(engine, subcommand)| (subcommand == "create").then_some(engine));
    match engine {
        Some("podman") => Ok("podman"),
        Some("podman-launcher") => Ok("podman-launcher"),
        Some("docker") => Ok("docker"),
        Some("lilipod") => Ok("lilipod"),
        _ => Err(io::Error::other("could not identify the Distrobox engine")),
    }
}

pub fn detect_engine() -> io::Result<&'static str> {
    match selected_engine()? {
        engine @ ("podman" | "docker") => Ok(engine),
        _ => Err(io::Error::other(
            "this command requires Distrobox with Podman or Docker",
        )),
    }
}

pub fn capture(command: &mut Command, operation: &str) -> io::Result<String> {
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

fn enter_command(name: &str, command: Option<&[OsString]>) -> Command {
    let mut process = Command::new("distrobox");
    process.args(["enter", "--name", name]);
    if let Some(command) = command {
        process.arg("--").args(command);
    }
    process
}

pub fn validate(manifest: &Path, name: &str) -> io::Result<()> {
    let text = std::fs::read_to_string(manifest)?;
    if !has_project_image(&text, name) {
        return Err(io::Error::other(format!(
            "distrobox.ini needs a [{name}] section with a nonempty image value"
        )));
    }
    let plan = capture(
        Command::new("distrobox")
            .args(["assemble", "create", "--dry-run", "--file"])
            .arg(manifest)
            .args(["--name", name]),
        "distrobox.ini validation",
    )?;
    validate_create_plan(&plan)
}

fn validate_create_plan(plan: &str) -> io::Result<()> {
    // Distrobox prints the image argument immediately after its entrypoint.
    let lines = plan.lines().map(str::trim);
    let mut images = lines
        .clone()
        .zip(lines.skip(1))
        .filter_map(|(line, image)| (line == "--entrypoint /usr/bin/entrypoint").then_some(image));
    let Some(image) = images.next() else {
        return Err(io::Error::other(
            "distrobox did not plan to create the project container",
        ));
    };
    if images.next().is_some()
        || image.is_empty()
        || image.contains('¤')
        || image.contains(char::is_whitespace)
    {
        return Err(io::Error::other(
            "distrobox.ini must resolve to one container with a single image",
        ));
    }
    Ok(())
}

fn has_project_image(text: &str, name: &str) -> bool {
    let mut selected = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            selected = &line[1..line.len() - 1] == name;
        } else if selected
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "image"
            && !value.trim().trim_matches(['\'', '"']).is_empty()
        {
            return true;
        }
    }
    false
}

pub fn stop(name: &str, status: &str) -> io::Result<()> {
    if !active_status(status)? {
        return Ok(());
    }
    let status = Command::new("distrobox")
        .args(["stop", "--yes", name])
        .status()?;
    if !status.success() || running(name)? {
        return Err(io::Error::other(
            "distrobox stop failed to stop the project container",
        ));
    }
    Ok(())
}

fn running(name: &str) -> io::Result<bool> {
    match state(name)? {
        Some(status) => active_status(&status),
        None => Ok(false),
    }
}

fn active_status(status: &str) -> io::Result<bool> {
    let status = status.to_ascii_lowercase();
    let word = status.split_whitespace().next().unwrap_or("");
    match word {
        "up" | "running" => Ok(true),
        "exited" | "stopped" | "created" | "configured" => Ok(false),
        _ => Err(io::Error::other(
            "unrecognized container status; refusing to assume it is stopped",
        )),
    }
}

pub fn remove(name: &str) -> io::Result<()> {
    let status = Command::new("distrobox")
        .args(["rm", "--force", name])
        .status()?;
    if !status.success() || exists(name)? {
        return Err(io::Error::other(
            "distrobox rm failed to remove the project container; ownership retained",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_exact_name_in_name_column() {
        let listing = "ID | NAME | STATUS | IMAGE\nabc | project-other | Up | project\n";
        assert!(find_status(listing, "project").unwrap().is_none());
    }
    #[test]
    fn finds_stopped_container() {
        assert!(
            find_status(
                "ID | NAME | STATUS | IMAGE\nabc | project | Exited | alpine\n",
                "project"
            )
            .unwrap()
            .is_some()
        );
    }
    #[test]
    fn refuses_unknown_output() {
        assert!(find_status("unexpected", "project").is_err());
    }
}
