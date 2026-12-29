use super::{Backend, distrobox, distrobox_manifest, toolbx, toolbx_manifest};
use crate::{process::exit_code, project::Project};
use std::{
    ffi::OsString,
    io::{self, BufRead, IsTerminal, Write},
    os::fd::AsFd,
    path::Path,
    process::{ExitCode, Stdio},
};

impl Backend {
    pub fn enter(
        self,
        project: &Project,
        command: Option<&[OsString]>,
        allow_post_install: bool,
    ) -> io::Result<ExitCode> {
        let status = self.prepare(project, allow_post_install)?;
        if status != ExitCode::SUCCESS {
            return Ok(status);
        }
        self.enter_command(project.name(), command)
            .status()
            .map(exit_code)
    }

    pub fn rebuild(
        self,
        project: &Project,
        dry_run: bool,
        allow_post_install: bool,
        preview_context: Option<&str>,
    ) -> io::Result<ExitCode> {
        let script = if dry_run {
            None
        } else {
            approved_script(project, allow_post_install)?
        };
        if self == Self::Toolbx {
            let status = toolbx::rebuild(project, dry_run, preview_context)?;
            if dry_run {
                return Ok(status);
            }
            return self.finish_creation(project, status, script.as_deref());
        }
        let file = project.manifest_file(Self::Distrobox);
        let status = distrobox::validate(&file, project.name(), dry_run, preview_context)?;
        if dry_run || status != ExitCode::SUCCESS {
            return Ok(status);
        }
        let status = self.remove(project.name())?;
        if status != ExitCode::SUCCESS {
            return Ok(status);
        }
        let status = distrobox::assemble(&file, project.name())?;
        self.finish_creation(project, status, script.as_deref())
    }

    pub fn prepare(self, project: &Project, allow_post_install: bool) -> io::Result<ExitCode> {
        if self.exists(project.name())? {
            return Ok(ExitCode::SUCCESS);
        }
        let script = approved_script(project, allow_post_install)?;
        let status = match self {
            Self::Distrobox => {
                distrobox::assemble(&project.manifest_file(Self::Distrobox), project.name())?
            }
            Self::Toolbx => toolbx::create(project.name(), &toolbx_manifest::read_image(project)?)?,
        };
        self.finish_creation(project, status, script.as_deref())
    }

    fn finish_creation(
        self,
        project: &Project,
        status: ExitCode,
        script: Option<&Path>,
    ) -> io::Result<ExitCode> {
        if status != ExitCode::SUCCESS {
            return Ok(status);
        }
        let Some(script) = script else {
            return Ok(ExitCode::SUCCESS);
        };
        let command = post_install_command(project.directory(), script);
        // Keep setup output out of stdout when a command follows creation.
        let diagnostics = io::stderr().as_fd().try_clone_to_owned()?;
        let status = self
            .enter_command(project.name(), Some(&command))
            .stdin(Stdio::null())
            .stdout(Stdio::from(diagnostics))
            .status()
            .map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("could not run {}: {error}", script.display()),
                )
            })?;
        if !status.success() {
            eprintln!(
                "devdistrobox: {} failed with {status}; the container was kept; fix the script and run `box -- sh ./box_post_install.sh` to retry",
                script.display()
            );
        }
        Ok(exit_code(status))
    }

    pub fn restore_snapshot(
        self,
        project: &Project,
        engine: &str,
        image: &str,
    ) -> io::Result<ExitCode> {
        let name = project.name();
        let source = match self {
            Self::Distrobox => {
                let source = distrobox_manifest::with_snapshot_image(
                    &project.manifest_file(Self::Distrobox),
                    name,
                    image,
                )?;
                distrobox::assemble_snapshot(&source, name, engine, image, true)?;
                source
            }
            Self::Toolbx => {
                toolbx_manifest::read_image(project)?;
                // Toolbx resolves untagged images by the bare ID.
                image.trim_start_matches("sha256:").to_owned()
            }
        };
        let status = self.remove(name)?;
        if status != ExitCode::SUCCESS {
            return Ok(status);
        }
        match self {
            Self::Distrobox => {
                distrobox::assemble_snapshot(&source, name, engine, image, false)?;
                Ok(ExitCode::SUCCESS)
            }
            Self::Toolbx => {
                let status = toolbx::create(name, &source)?;
                if status != ExitCode::SUCCESS {
                    return Err(io::Error::other(
                        "Toolbx could not recreate the project container",
                    ));
                }
                Ok(status)
            }
        }
    }
}

fn approved_script(project: &Project, allowed: bool) -> io::Result<Option<std::path::PathBuf>> {
    let Some(script) = project.post_install_script()? else {
        return Ok(None);
    };
    if allowed {
        return Ok(Some(script));
    }

    let input = io::stdin();
    let output = io::stderr();
    if !input.is_terminal() || !output.is_terminal() {
        return Err(io::Error::other(
            "box_post_install.sh requires explicit approval: use an interactive terminal or review it and pass --allow-post-install",
        ));
    }
    if !confirm_post_install(&script, input.lock(), output.lock())? {
        return Err(io::Error::other(
            "post-install script was not approved; cancelled before changing the container",
        ));
    }
    Ok(Some(script))
}

fn confirm_post_install(
    script: &Path,
    mut input: impl BufRead,
    mut output: impl Write,
) -> io::Result<bool> {
    write!(
        output,
        "Do you trust {script:?} and want to run it inside the container? [y/N] "
    )?;
    output.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    let answer = answer.trim();
    Ok(answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes"))
}

fn post_install_command(directory: &Path, script: &Path) -> [OsString; 6] {
    [
        OsString::from("sh"),
        OsString::from("-c"),
        OsString::from("cd \"$1\" && exec sh \"$2\""),
        OsString::from("devdistrobox-post-install"),
        directory.as_os_str().to_owned(),
        script.as_os_str().to_owned(),
    ]
}

#[cfg(test)]
mod tests {
    use super::{confirm_post_install, post_install_command};
    use std::{ffi::OsString, path::Path};

    #[test]
    fn accepts_explicit_post_install_approval() {
        let script = Path::new("/work/project/box_post_install.sh");
        let mut prompt = Vec::new();
        assert!(confirm_post_install(script, &b" YES \n"[..], &mut prompt).unwrap());
        assert_eq!(
            String::from_utf8(prompt).unwrap(),
            "Do you trust \"/work/project/box_post_install.sh\" and want to run it inside the container? [y/N] "
        );
    }

    #[test]
    fn refuses_post_install_when_enter_accepts_the_default() {
        let script = Path::new("/work/project/box_post_install.sh");
        assert!(!confirm_post_install(script, &b"\n"[..], Vec::new()).unwrap());
    }

    #[test]
    fn refuses_post_install_when_input_is_closed() {
        let script = Path::new("/work/project/box_post_install.sh");
        assert!(!confirm_post_install(script, &b""[..], Vec::new()).unwrap());
    }

    #[test]
    fn preserves_post_install_paths_as_shell_arguments() {
        let directory = Path::new("/work/project with spaces;touch unexpected");
        let script = directory.join("box_post_install.sh");
        assert_eq!(
            post_install_command(directory, &script),
            [
                OsString::from("sh"),
                OsString::from("-c"),
                OsString::from("cd \"$1\" && exec sh \"$2\""),
                OsString::from("devdistrobox-post-install"),
                directory.as_os_str().to_owned(),
                script.into_os_string(),
            ]
        );
    }
}
