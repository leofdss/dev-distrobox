# Dev Distrobox TODO

The first release should deliver the commands in the [README](README.md) and
one standalone Linux binary per supported architecture.

Start each feature branch from `main` after its prerequisites are merged.
Follow [AGENTS.md](AGENTS.md) for tests and validation.

## 1. Base project — `main`

- [x] Set up the Rust CLI with `--help` and `--version`.
- [x] Verify the VS Code Dev Container with Podman on the host.
- [x] Add the check, installer and release scripts, the manual GitHub workflow
  and the OpenCode instructions.
- [x] Build static binaries for x86-64, ARM64 and RISC-V 64. Test the local
  installation and the `box` symlink on x86-64.
- [x] Commit the scaffold and set up `main` on GitHub.

## 2. Create and enter the project container — `feat/project-container`

- [x] Define how the CLI reads `distrobox.ini` from the current directory and
  report missing or invalid configuration before creating a container.
- [x] Derive the container name from the directory name. Record the project
  directory for that name under `~/.config/devdistrobox` and report conflicts
  when a different directory already uses the name.
- [x] Implement `box` to create the container when needed and enter it with
  Distrobox. Keep the project mapping consistent after a failed creation or retry.
- [x] Implement `box -- <command>` using the same lookup and creation flow.
  Forward arguments, streams and the command's exit status.
- [x] Test name conflicts, failed creation, retry, argument forwarding and exit
  status. Verify creation and entry on the Linux host.

## 3. Manage the container lifecycle — `feat/container-lifecycle`

- [x] Implement `box stop`, `box rm` and `box rebuild` for the current project.
- [x] Define the results for missing and already stopped containers. Keep the
  project mapping consistent when removal or recreation fails.
- [x] Test that lifecycle commands refuse to change a container that belongs
  to another project. Verify stop, remove and rebuild on the host.

## 4. Save and restore snapshots — `feat/snapshots`

- [x] Define snapshot keys and how they map to images for the current project.
- [x] Implement `box snapshot` and `box snapshot list`. Use Distrobox where
  possible and detect the engine before making a direct engine call.
- [x] Implement `box rollback <key>`. Verify the key and image before removing
  the current container. Report recovery steps if recreation fails.
- [x] Test invalid keys, project isolation and failed restore. Verify a snapshot
  and rollback on the host.

## 5. Open VS Code in the project container — `feat/vscode-remote`

- [x] Reuse the container setup from `box` and resolve VS Code on the host.
  Try the Flatpak version when the `code` command is unavailable.
- [x] Set up the Remote Development extensions and open the project inside the
  container as a non-root user.
- [x] Test host command selection and error handling. Verify that VS Code opens
  the correct project and can edit files as the container user.

## 6. Prepare the first release — `chore/first-release`

- [x] Update help and README examples for the implemented commands.
- [x] Run the standard checks in the dev container and the integration checks
  on the host. Rebuild all three release binaries and verify their architecture
  and static linking.
- [x] Confirm the release version in `Cargo.toml` and `Cargo.lock`. Merge the
  release preparation branch into `main` and tag that commit with `vX.Y.Z`.
- [ ] Run the GitHub **Release** workflow manually. Verify the three published
  assets and install from the published release on the host.
