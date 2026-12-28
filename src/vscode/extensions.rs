use crate::{containers::Backend, project::Project};
use std::{ffi::OsString, io, process::ExitCode};

const SERVER_WAIT_SECONDS: &str = "60";

const FIND_SERVER_SCRIPT: &str = r#"for candidate in "$HOME"/.vscode-server/bin/*/bin/code-server; do
  if [ -x "$candidate" ]; then
    printf 'available\n'
    exit 0
  fi
done
"#;

const INSTALL_SCRIPT: &str = r#"set -eu
wait=$1
shift
server=
elapsed=0
while [ -z "$server" ]; do
  for candidate in "$HOME"/.vscode-server/bin/*/bin/code-server; do
    if [ -x "$candidate" ]; then
      server=$candidate
      break
    fi
  done
  if [ -n "$server" ]; then
    break
  fi
  if [ "$elapsed" -ge "$wait" ]; then
    printf '%s\n' 'VS Code Server did not start in the project container; cannot install recommended extensions' >&2
    exit 1
  fi
  sleep 1
  elapsed=$((elapsed + 1))
done
installed=$("$server" --list-extensions)
for extension in "$@"; do
  present=false
  while IFS= read -r current; do
    if [ "$current" = "$extension" ]; then
      present=true
      break
    fi
  done <<EOF
$installed
EOF
  if [ "$present" = false ]; then
    "$server" --install-extension "$extension" || exit $?
  fi
done
"#;

pub(super) fn server_available(backend: Backend, project: &Project) -> io::Result<bool> {
    let command = [
        OsString::from("sh"),
        OsString::from("-c"),
        OsString::from(FIND_SERVER_SCRIPT),
        OsString::from("sh"),
    ];
    let output = backend.capture_command(
        project.name(),
        &command,
        "checking the project container VS Code Server",
    )?;
    Ok(!output.trim().is_empty())
}

pub(super) fn install(
    backend: Backend,
    project: &Project,
    extensions: &[String],
    wait: bool,
) -> io::Result<ExitCode> {
    if extensions.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let mut command = vec![
        OsString::from("sh"),
        OsString::from("-c"),
        OsString::from(INSTALL_SCRIPT),
        OsString::from("sh"),
        OsString::from(if wait { SERVER_WAIT_SECONDS } else { "0" }),
    ];
    command.extend(extensions.iter().cloned().map(OsString::from));
    backend.enter(project, Some(&command), false)
}
