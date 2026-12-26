use super::{Backend, distrobox, distrobox_manifest, toolbx, toolbx_manifest};
use crate::{process::exit_code, project::Project};
use std::{ffi::OsString, io, process::ExitCode};

impl Backend {
    pub fn enter(self, project: &Project, command: Option<&[OsString]>) -> io::Result<ExitCode> {
        let status = self.prepare(project)?;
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
        preview_context: Option<&str>,
    ) -> io::Result<ExitCode> {
        if self == Self::Toolbx {
            return toolbx::rebuild(project, dry_run, preview_context);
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
        distrobox::assemble(&file, project.name())
    }

    pub fn prepare(self, project: &Project) -> io::Result<ExitCode> {
        if self.exists(project.name())? {
            return Ok(ExitCode::SUCCESS);
        }
        match self {
            Self::Distrobox => {
                distrobox::assemble(&project.manifest_file(Self::Distrobox), project.name())
            }
            Self::Toolbx => toolbx::create(project.name(), &toolbx_manifest::read_image(project)?),
        }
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
