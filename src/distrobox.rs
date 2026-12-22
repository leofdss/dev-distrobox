use std::{
    io,
    path::Path,
    process::{Command, ExitStatus, Stdio},
};

pub fn exists(name: &str) -> io::Result<bool> {
    let output = Command::new("distrobox")
        .args(["list", "--no-color"])
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("distrobox list failed"));
    }
    let listing = std::str::from_utf8(&output.stdout)
        .map_err(|_| io::Error::other("distrobox list returned invalid UTF-8"))?;
    contains_name(listing, name)
}

fn contains_name(listing: &str, name: &str) -> io::Result<bool> {
    let mut lines = listing.lines().filter(|line| !line.trim().is_empty());
    let header = lines
        .next()
        .ok_or_else(|| io::Error::other("missing distrobox list header"))?;
    if header.split('|').map(str::trim).collect::<Vec<_>>() != ["ID", "NAME", "STATUS", "IMAGE"] {
        return Err(io::Error::other("unrecognized distrobox list format"));
    }
    let mut found = false;
    for line in lines {
        let fields: Vec<_> = line.split('|').map(str::trim).collect();
        if fields.len() != 4 || fields[1].is_empty() {
            return Err(io::Error::other("unrecognized distrobox list row"));
        }
        found |= fields[1] == name;
    }
    Ok(found)
}

pub fn assemble(manifest: &Path, name: &str) -> io::Result<()> {
    let status = Command::new("distrobox")
        .args(["assemble", "create", "--file"])
        .arg(manifest)
        .args(["--name", name])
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

pub fn enter(name: &str, command: Option<&[std::ffi::OsString]>) -> io::Result<ExitStatus> {
    let mut process = Command::new("distrobox");
    process.args(["enter", "--name", name]);
    if let Some(command) = command {
        process.arg("--").args(command);
    }
    process.status()
}

pub fn validate(manifest: &Path, name: &str) -> io::Result<()> {
    let text = std::fs::read_to_string(manifest)?;
    if !has_project_image(&text, name) {
        return Err(io::Error::other(format!(
            "distrobox.ini needs a [{name}] section with a nonempty image value"
        )));
    }
    let status = Command::new("distrobox")
        .args(["assemble", "create", "--dry-run", "--file"])
        .arg(manifest)
        .args(["--name", name])
        .stdout(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(io::Error::other("distrobox.ini validation failed"));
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_exact_name_in_name_column() {
        let listing = "ID | NAME | STATUS | IMAGE\nabc | project-other | Up | project\n";
        assert!(!contains_name(listing, "project").unwrap());
    }
    #[test]
    fn finds_stopped_container() {
        assert!(
            contains_name(
                "ID | NAME | STATUS | IMAGE\nabc | project | Exited | alpine\n",
                "project"
            )
            .unwrap()
        );
    }
    #[test]
    fn refuses_unknown_output() {
        assert!(contains_name("unexpected", "project").is_err());
    }
}
