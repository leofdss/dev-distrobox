use super::Backend;
use std::{ffi::OsStr, io, path::Path};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfiguredBackend {
    Distrobox,
    Toolbx,
    LegacyToolbx,
}

impl ConfiguredBackend {
    pub fn backend(self) -> Backend {
        match self {
            Self::Distrobox => Backend::Distrobox,
            Self::Toolbx | Self::LegacyToolbx => Backend::Toolbx,
        }
    }

    fn reason(self) -> SelectionReason {
        match self {
            Self::Distrobox | Self::Toolbx => SelectionReason::Manifest,
            Self::LegacyToolbx => SelectionReason::LegacyToolbxComment,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionReason {
    Explicit,
    Manifest,
    LegacyToolbxComment,
    Automatic,
    AutomaticFallback { unavailable: Backend },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BackendSelection {
    backend: Backend,
    reason: SelectionReason,
}

impl BackendSelection {
    pub fn backend(self) -> Backend {
        self.backend
    }

    #[cfg(test)]
    pub fn reason(self) -> SelectionReason {
        self.reason
    }

    pub fn describe(self, manifest: Option<&Path>) -> String {
        let manifest = manifest
            .and_then(Path::file_name)
            .and_then(OsStr::to_str)
            .unwrap_or("none");
        let reason = match self.reason {
            SelectionReason::Explicit => {
                format!("explicit --backend {}", self.backend.name())
            }
            SelectionReason::Manifest => {
                format!("manifest selects {}", self.backend.label())
            }
            SelectionReason::LegacyToolbxComment => {
                "legacy backend comment in distrobox.ini selects Toolbx".to_owned()
            }
            SelectionReason::Automatic => {
                "automatic selection: distrobox is available on PATH".to_owned()
            }
            SelectionReason::AutomaticFallback { unavailable } => format!(
                "automatic fallback: {} is unavailable on PATH",
                unavailable.program()
            ),
        };
        format!(
            "backend: {} (manifest {manifest}; {reason})",
            self.backend.name()
        )
    }
}

pub(super) fn select_backend(
    preferred: Option<Backend>,
    configured: Option<ConfiguredBackend>,
    available: impl Fn(Backend) -> bool,
) -> io::Result<BackendSelection> {
    if let Some(backend) = preferred {
        if !available(backend) {
            return Err(unavailable_error(backend, &available));
        }
        return Ok(BackendSelection {
            backend,
            reason: SelectionReason::Explicit,
        });
    }
    if let Some(configured) = configured {
        let backend = configured.backend();
        if !available(backend) {
            return Err(unavailable_error(backend, &available));
        }
        return Ok(BackendSelection {
            backend,
            reason: configured.reason(),
        });
    }
    if available(Backend::Distrobox) {
        return Ok(BackendSelection {
            backend: Backend::Distrobox,
            reason: SelectionReason::Automatic,
        });
    }
    if available(Backend::Toolbx) {
        return Ok(BackendSelection {
            backend: Backend::Toolbx,
            reason: SelectionReason::AutomaticFallback {
                unavailable: Backend::Distrobox,
            },
        });
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!(
            "install Distrobox ({}) or Toolbx ({}) to manage project containers",
            Backend::Distrobox.program(),
            Backend::Toolbx.program()
        ),
    ))
}

fn unavailable_error(backend: Backend, available: &impl Fn(Backend) -> bool) -> io::Error {
    let alternative = match backend {
        Backend::Distrobox => Backend::Toolbx,
        Backend::Toolbx => Backend::Distrobox,
    };
    let message = if available(alternative) {
        format!(
            "{} is unavailable on PATH; {} is available ({}); use --backend {}",
            backend.program(),
            alternative.label(),
            alternative.program(),
            alternative.name()
        )
    } else {
        format!(
            "{} is unavailable on PATH; install Distrobox ({}) or Toolbx ({})",
            backend.program(),
            Backend::Distrobox.program(),
            Backend::Toolbx.program()
        )
    };
    io::Error::new(io::ErrorKind::NotFound, message)
}

pub(super) fn available_backend(available: impl Fn(Backend) -> bool) -> Option<Backend> {
    [Backend::Distrobox, Backend::Toolbx]
        .into_iter()
        .find(|backend| available(*backend))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_distrobox_when_both_are_available() {
        let selection = select_backend(None, None, |_| true).unwrap();
        assert_eq!(selection.backend(), Backend::Distrobox);
        assert_eq!(selection.reason(), SelectionReason::Automatic);
        assert_eq!(
            selection.describe(Some(Path::new("distrobox.ini"))),
            "backend: distrobox (manifest distrobox.ini; automatic selection: distrobox is available on PATH)"
        );
    }

    #[test]
    fn falls_back_to_toolbx_when_distrobox_is_unavailable() {
        let selection = select_backend(None, None, |backend| backend == Backend::Toolbx).unwrap();
        assert_eq!(selection.backend(), Backend::Toolbx);
        assert_eq!(
            selection.reason(),
            SelectionReason::AutomaticFallback {
                unavailable: Backend::Distrobox
            }
        );
        assert_eq!(
            selection.describe(Some(Path::new("toolbox.conf"))),
            "backend: toolbx (manifest toolbox.conf; automatic fallback: distrobox is unavailable on PATH)"
        );
    }

    #[test]
    fn reports_unavailable_explicit_backend_and_available_alternative() {
        let error = select_backend(Some(Backend::Toolbx), None, |backend| {
            backend == Backend::Distrobox
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(
            error.to_string(),
            "toolbox is unavailable on PATH; Distrobox is available (distrobox); use --backend distrobox"
        );
    }

    #[test]
    fn refuses_manifest_backend_when_its_executable_is_missing() {
        let error = select_backend(None, Some(ConfiguredBackend::Distrobox), |backend| {
            backend == Backend::Toolbx
        })
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("distrobox is unavailable on PATH")
        );
        assert!(error.to_string().contains("Toolbx is available (toolbox)"));
    }

    #[test]
    fn reports_explicit_selection_over_installed_distrobox() {
        let selection = select_backend(Some(Backend::Toolbx), None, |_| true).unwrap();
        assert_eq!(selection.backend(), Backend::Toolbx);
        assert_eq!(
            selection.describe(Some(Path::new("/work/project/toolbox.conf"))),
            "backend: toolbx (manifest toolbox.conf; explicit --backend toolbx)"
        );
    }

    #[test]
    fn reports_manifest_selection_reason() {
        let selection = select_backend(None, Some(ConfiguredBackend::Distrobox), |_| true).unwrap();
        assert_eq!(
            selection.describe(Some(Path::new("distrobox.ini"))),
            "backend: distrobox (manifest distrobox.ini; manifest selects Distrobox)"
        );
        let legacy = select_backend(None, Some(ConfiguredBackend::LegacyToolbx), |_| true).unwrap();
        assert_eq!(
            legacy.describe(Some(Path::new("toolbox.conf"))),
            "backend: toolbx (manifest toolbox.conf; legacy backend comment in distrobox.ini selects Toolbx)"
        );
    }

    #[test]
    fn requires_a_backend_when_none_are_available() {
        let error = select_backend(None, None, |_| false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(error.to_string().contains("distrobox"));
        assert!(error.to_string().contains("toolbox"));
    }
}
