# Dev Distrobox

Dev Distrobox aims to give each project a development environment based on Distrobox.
The Rust CLI will run from the terminal. VS Code is optional for end users.

The initial binary supports `--help` and `--version`.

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
future Distrobox integration tests.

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
Add this directory to `PATH` if needed.

## Release

Develop on a branch and release from `main`. Push a version tag that matches
`Cargo.toml`, such as `v0.1.0`. In GitHub Actions, start **Release** manually
and enter that tag. The workflow builds the tagged source and publishes the three
binaries. The build script works without GitHub.

## Planned CLI

| Command | Behavior |
| --- | --- |
| `box` | Enter the project's container. Create it from `distrobox.ini` when needed. |
| `box -- <command>` | Run a command inside the project's container. |
| `box rebuild` | Recreate the container. |
| `box stop` | Stop the container. |
| `box rm` | Stop and remove the container. |
| `box snapshot` | Save a container image and print its snapshot key. |
| `box snapshot list` | List snapshots. |
| `box rollback <key>` | Recreate the container from a snapshot. |
| `box code` | Prepare the container, set up VS Code Remote Development and open the project as a non-root user. Try Flatpak when the host has no `code` command. |

Use the current directory name for the container name. Report a conflict when
the same name is in use by a different directory. Store user configuration in
`~/.config/devdistrobox`. Distrobox is the only required external program for
the core CLI. The optional `box code` command requires VS Code.
