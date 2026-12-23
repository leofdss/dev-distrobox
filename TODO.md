# Roadmap to 1.0.0

The milestones group work by outcome. A checked item means the work is in the
checkout. Release tags and published binaries follow the [release workflow](README.md#release).

## 0.4.0 · Repeatable integration checks

- [x] Add an opt-in integration script that uses a unique project name and
  cleans up its own container and snapshot images.
- [x] Cover command forwarding, reuse, stop, removal, rebuild, snapshot
  ownership, and rollback in Distrobox with a real engine.
- [x] Document how to verify the first Dev Containers connection with native
  VS Code and Flatpak in a graphical session.

## 0.5.0 · Container diagnostics

- [x] Add `box status` with the container name, the selected engine, and the
  current status, including when the project container is missing.
- [x] Add `box rebuild --dry-run` to validate the manifest and print the
  Distrobox creation plan before any replacement.

## 0.6.0 · Snapshot lifecycle

- [x] Add `box snapshot rm <key>` for snapshots owned by the current project.
- [x] Verify that a container using a snapshot prevents its removal and that
  the same snapshot can be used to retry a failed restore.
- [x] Document snapshot behavior with a stopped container and with an engine
  that cannot pause a running container.

## 0.7.0 · Terminal editors

The current command forwarding works with an editor available in the container.
For example, `box -- vim README.md`, `box -- nvim README.md`, or
`box -- nano README.md`.

- [ ] Add one command for opening files inside the project container with Vim
  (`vim`), Neovim (`nvim`), or Nano (`nano`). Choose the CLI syntax before
  adding the command to the public contract.
- [ ] Reuse `box --` semantics for container selection, terminal input, file
  arguments with spaces, and editor exit codes.
- [ ] Report which executable is missing inside the container and let the
  project manifest control editor installation.
- [ ] Test all three editors in an interactive terminal and cover missing
  executables and file argument forwarding with deterministic tests.

The Neovim 0.13.0 terminal check through `box --` has verified opening, editing,
and saving a file with spaces in its name. The dedicated command and the Vim
and Nano checks are pending.

## 0.9.0 · Release candidate

- [ ] Verify a clean install and an update from `v0.3.0` with the candidate
  release binary.
- [ ] Run the real integration suite with Podman and Docker. Record the tested
  engine versions and the native and Flatpak editor combinations that passed.
- [ ] Run `--version` and `--help` for the candidate binaries on x86-64,
  ARM64, and RISC-V 64, using emulation where applicable.

For the development build, a clean install and an upgrade from the published
`v0.3.0` passed in temporary profiles. The CLI also ran on x86-64 and under QEMU
for ARM64 and RISC-V 64. The real integration checks passed with Distrobox
1.8.2.5 and Podman 5.4.2 (nested, stopped snapshots), Podman 6.2.1 (host, running
snapshots), and Docker 29.10.1 (rootless with `vfs`, stopped snapshots). Repeat
these checks on the release candidate.

## 1.0.0 · Stable CLI contract

- [x] Document how project directories select containers and snapshots, the
  command exit statuses, and the data affected by removal, rebuild, and rollback.
- [ ] Review the command syntax and stdout formats against the release
  candidate, including the terminal editor command.
- [ ] Confirm the release candidate passes the published compatibility and
  installation checks before tagging `v1.0.0`.
