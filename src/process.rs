use std::{
    io::{self, Write},
    process::{Command, ExitCode, ExitStatus, Stdio},
};

pub fn capture(command: &mut Command, operation: &str) -> io::Result<String> {
    let output = command.stdin(Stdio::null()).output()?;
    if !output.status.success() {
        return Err(failure(operation, &String::from_utf8_lossy(&output.stderr)));
    }
    if !output.stderr.is_empty() {
        io::stderr().write_all(&output.stderr)?;
    }
    String::from_utf8(output.stdout)
        .map_err(|_| io::Error::other(format!("{operation} returned invalid UTF-8")))
}

#[derive(Debug, PartialEq, Eq)]
enum RuntimeDirectoryFailure {
    ReadOnly,
    PermissionDenied,
}

fn failure(operation: &str, stderr: &str) -> io::Error {
    let stderr = stderr.trim();
    if let Some(reason) = runtime_directory_failure(stderr) {
        let reason = match reason {
            RuntimeDirectoryFailure::ReadOnly => "runtime directory is read-only",
            RuntimeDirectoryFailure::PermissionDenied => "runtime directory permission denied",
        };
        let detail = if stderr.is_empty() {
            String::new()
        } else {
            format!(": {stderr}")
        };
        return io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("container engine access failed: {reason}{detail}"),
        );
    }
    if stderr.is_empty() {
        io::Error::other(format!("{operation} failed"))
    } else {
        io::Error::other(format!("{operation} failed: {stderr}"))
    }
}

fn runtime_directory_failure(stderr: &str) -> Option<RuntimeDirectoryFailure> {
    let stderr = stderr.to_ascii_lowercase();
    if !stderr.contains("/libpod") && !stderr.contains("runtime directory") {
        return None;
    }
    if stderr.contains("read-only file system") {
        Some(RuntimeDirectoryFailure::ReadOnly)
    } else if stderr.contains("permission denied") {
        Some(RuntimeDirectoryFailure::PermissionDenied)
    } else {
        None
    }
}

pub fn exit_code(status: ExitStatus) -> ExitCode {
    ExitCode::from(
        status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_read_only_podman_runtime_directory_with_original_error() {
        let error = failure(
            "listing Toolbx containers",
            "chmod /run/user/1000/libpod: read-only file system\n",
        );
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        let message = error.to_string();
        assert!(message.contains("container engine access failed"));
        assert!(message.contains("chmod /run/user/1000/libpod: read-only file system"));
    }

    #[test]
    fn reports_permission_denied_podman_runtime_directory_distinctly() {
        let error = failure(
            "listing Toolbx containers",
            "mkdir /run/user/1000/libpod: permission denied\n",
        );
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            error.to_string(),
            "container engine access failed: runtime directory permission denied: mkdir /run/user/1000/libpod: permission denied"
        );
    }

    #[test]
    fn keeps_other_command_stderr_in_failure() {
        let error = failure("listing containers", "permission denied for database\n");
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert_eq!(
            error.to_string(),
            "listing containers failed: permission denied for database"
        );
    }

    #[test]
    fn omits_empty_stderr_suffix() {
        let error = failure("listing containers", "\n");
        assert_eq!(error.to_string(), "listing containers failed");
    }
}
