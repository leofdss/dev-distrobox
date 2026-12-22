# Dev Distrobox

Dev Distrobox gives each project a development environment based on Distrobox.
Use `box` from the terminal, or `box code` to work in VS Code.

## Develop

1. On the Linux host, install Podman and the VS Code Dev Containers extension.
2. In VS Code **User Settings**, set `dev.containers.dockerPath` to `podman`.
3. Open this repo and run **Dev Containers: Reopen in Container** from the Command Palette.

Run the checks in the container:

```bash
./scripts/check.sh
cargo run --locked --offline -- --version
```

The development container mounts the repo at `/workspace`. Use the Linux host for
real Distrobox integration tests. Run the simulated project container checks separately:

```bash
timeout 600 ./scripts/check-project-container.sh </dev/null
```

This Bash script builds offline, uses an isolated temporary HOME and fake Distrobox,
and checks creation, reuse, conflicts, validation, failed or interrupted creation
and retry, argument, stream and exit status forwarding, snapshot isolation,
rollback and VS Code launcher selection.
It needs no container engine and does not replace real host integration checks.

## Build and install

Run `./scripts/release.sh` in the dev container to build static Linux binaries for
x86-64, ARM64 and RISC-V 64 in `dist/`. Pass one or more architecture names
(`x86_64`, `aarch64`, `riscv64`) to select the output. The script also runs on
Linux with the pinned Rust toolchain, the target standard libraries and the
matching GNU C cross-compilers and libc development packages.

Install a local build:

```bash
./scripts/install.sh "./dist/devdistrobox-linux-$(uname -m)"
```

After the first GitHub release, install the latest release:

```bash
curl -fsSL https://raw.githubusercontent.com/leofdss/dev-distrobox/main/scripts/install.sh | bash
```

The installer puts `devdistrobox` and the `box` symlink in `~/.local/bin`.
Add this directory to `PATH` if needed. An update can reuse the installer's
`box` symlink. If another file or symlink already uses that name, the installer
preserves it and stops.

## Release

Develop on a branch and release from `main`. Push a version tag that matches
`Cargo.toml`, such as `v0.1.0`. In GitHub Actions, start **Release** manually
and enter that tag. The workflow builds the tagged source and publishes the three
binaries. The build script works without GitHub.

## CLI

| Command | Behavior |
| --- | --- |
| `box` | Enter the project's container. Create it from `distrobox.ini` when needed. |
| `box -- <command>` | Run a command inside the project's container. |
| `box stop` | Stop the project container. |
| `box rm` | Remove the project container. |
| `box rebuild` | Validate and recreate the project container without entering it. |
| `box snapshot` | Save the project container as a local image and print its snapshot key. |
| `box snapshot list` | Print one local snapshot key per line for the current project. |
| `box rollback <key>` | Recreate the project container from a local snapshot. |
| `box code` | Open the project in VS Code using the project container. |
| `box --help` | Show the command reference. |
| `box --version` | Show the installed version. |

Use the current directory name for the container name. Report a conflict when
the same name is in use by a different directory. Store user configuration in
`~/.config/devdistrobox`. Distrobox is the only required external program for
the core CLI. The optional `box code` command requires VS Code.

## Project manifest

Run `box` from the project directory. To create its container, add a
`distrobox.ini` file there. The section name must match the directory name,
and that section must define a nonempty `image` value. For a directory named
`my-project`, use:

```ini
[my-project]
image=docker.io/library/ubuntu:24.04
```

From that directory, run `box` to create and enter the container. After exiting
the shell, run a single command with `box -- pwd` or open the project in VS Code
with `box code`.

The directory name must start with an ASCII letter or digit and contain only
ASCII letters, digits, underscores, dots or hyphens. The CLI checks the matching
section and image, then asks Distrobox Assemble to validate the configuration
with a dry run before recording ownership or creating the container.
Distrobox Assemble interprets the remaining options. An existing project
container can be entered without a manifest.

On the tested Linux host (Distrobox 1.8.2.5 with Podman), command arguments
with spaces and empty arguments work. A non-UTF-8 argument byte (`ff`) became
the UTF-8 replacement character when passed through Podman, including with
direct `podman exec` and `distrobox enter`. The CLI passes arguments unchanged
to Distrobox, but this host setup cannot preserve arbitrary argument bytes.
Binary standard input is preserved.
When `box -- <command>` creates the container, creation messages go to stderr
so stdout can be used by the command.

## Container lifecycle

Run `box stop` when you are done working, then `box` to start and enter the same
container later. After changing `distrobox.ini`, run `box rebuild` to apply the
new configuration. Use `box rm` to remove the container when you no longer need it.

`box stop` succeeds when the container is missing or already stopped.
`box rm` removes the container and releases the project claim only after confirming
its disappearance. A missing container succeeds and releases a stale project claim.
Project claims record the Distrobox engine. If you switch from Podman to Docker,
for example, select Podman again before operating on a project claimed there.
Claims written by v0.1.0 acquire their engine when the existing container is found.
If a legacy container is missing, verify its absence in the original engine before
removing its stale `~/.config/devdistrobox/projects/<name>.owner` file.
Removal and rebuild delete data in the container writable layer. The mounted home
directory is kept. Failed removal keeps
the claim so the same project can retry.

`box rebuild` checks that the manifest's dry run produces one container with a
single image before removal, then recreates the container
without entering it. It also creates a missing container. Ownership stays claimed
through removal and failed or interrupted recreation, allowing the same project to
retry. All lifecycle commands refuse containers claimed by another project or
existing containers without a claim. The project name lock covers every mutation.

## Snapshots

Run `box snapshot` after creating the project container, then use
`box snapshot list` to find its key again. A key is the full local image ID
as 64 lowercase hexadecimal characters. Images are stored by the Podman or Docker
engine selected by Distrobox and are scoped to the project's canonical directory.
Listing also works after removing the project container.

To save the current state in a shell variable and restore it later in the same
shell, run `key=$(box snapshot)` and then `box rollback "$key"` when ready.

A snapshot captures the container filesystem. Mounted directories, including
the project and home directories, are stored separately. Snapshot images are
untagged, so engine image pruning can remove them.

Pass a full key printed by `box snapshot list` to `box rollback <key>`.
Rollback checks the snapshot and the current project's `distrobox.ini` before
removing the existing container. It uses the current manifest for mounts and
other container settings, with the local snapshot as the image source. A
missing container can also be restored. Rollback replaces the container
writable layer and preserves mounted data. If recreation fails, fix the
reported error and retry with the same key.

## VS Code

Run `box code` from the project directory on the Linux host. It uses the
same container as `box`, checks that the project directory is writable by
the Distrobox non-root user, and opens that directory with Dev Containers.
It uses the host `code` command when available and tries Flatpak
(`com.visualstudio.code`) otherwise.

Dev Distrobox uses a separate VS Code data directory under
`~/.config/devdistrobox/vscode` for each editor and engine. On first use
it sets the engine and the attached container's remote user, and installs the
Dev Containers extension if needed. Subsequent launches reuse the editor's
saved settings and connection configuration.

On the first connection, Dev Containers asks whether you trust the container.
Confirm in VS Code if you trust the container's origin.
