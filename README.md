# Dev Distrobox

Open your project in **VS Code**, attached to its local Distrobox or Toolbx
container.

```bash
box code
```

Run the command from your project directory on Linux. It starts or creates the
container, sets up the Dev Containers connection, and opens the project folder.
The editor runs on the host, while the integrated terminal and remote extensions
run inside the container. Workspace recommendations in
`.vscode/extensions.json` are installed there when the VS Code Server is
available.

## Install

Install VS Code on Linux and choose one of these backends.

- Distrobox with Podman or Docker. [Install Distrobox](https://distrobox.it/#installation).
- Toolbx with Podman. [Install Toolbx](https://containertoolbx.org/install/).

Install Dev Distrobox with the stable release installer.

```bash
curl -fsSL https://raw.githubusercontent.com/leofdss/dev-distrobox/main/scripts/install.sh | bash
```

Add `~/.local/bin` to `PATH` if needed. The installer adds `devdistrobox` and
its `box` symlink. If `box` is already used by another program, it keeps that
command and stops. This README describes the current checkout.
[Published releases](https://github.com/leofdss/dev-distrobox/releases) ·
[Build from source](#build-from-source).

## Quick start

From a project without a container manifest, initialize it and open the editor.

```bash
box init
box code
```

Choose Distrobox or Toolbx at the prompt. `box init` writes an Ubuntu manifest
for that backend. If the project already has a `distrobox.ini` or
`toolbox.conf`, run `box code` directly.

On the first connection, VS Code may ask if you trust the container. Once
connected, check the remote indicator in VS Code. The integrated terminal
should open in the project directory inside the container. Run `box code`
again whenever you want to reopen the project.

If the project has a `box_post_install.sh`, review it before the first launch.
`box code` asks whether you trust the script and want to run it. Use
`box code --allow-post-install` to approve it in advance, including in
automation. Approval lasts for that command.
[Post-install setup](docs/usage.md#post-install-script).

## VS Code

`box code` uses the host `code` command first and falls back to Flatpak
(`com.visualstudio.code`). Use a flag to choose the installation directly.

```bash
box code --native
box code --flatpak
```

The command uses your regular VS Code profile and installs the Dev Containers
extension if needed. If the editor opens but cannot find a Podman container,
check the Dev Containers **Docker Path** setting for your VS Code installation.
[Podman and Flatpak setup](docs/usage.md#podman-and-dev-containers) ·
[Workspace extensions](docs/usage.md#container-extensions).

## Container commands

The terminal commands are shortcuts for operations you can perform directly
with Distrobox or Toolbx.

| Command | Use it to |
| --- | --- |
| `box` | Enter the project container |
| `box -- <command>` | Run a command inside it |
| `box status` | See the selected backend and container status |
| `box rebuild` | Recreate the container after a manifest change |
| `box preflight` | Check engine access and device paths |

[Command reference](docs/usage.md#cli) ·
[Project manifests](docs/usage.md#project-manifests) ·
[Snapshots and rollback](docs/usage.md#snapshots).

## Develop

The project itself runs in a Toolbx container. From the Dev Distrobox checkout,
review the post-install script and run `box --allow-post-install` to create
the development environment. [Development guide](docs/development.md).

### Run checks

Run `./scripts/check.sh` twice inside the development container.
[Setup and integration checks](docs/development.md#run-checks).

### Build from source

Use the pinned Rust toolchain and a C compiler. The
[build instructions](docs/development.md#build-from-source) cover local
installation and static binaries for x86-64, ARM64 and RISC-V 64.

### Release

A version tag on `main` starts the GitHub release workflow.
[Release instructions](docs/development.md#release).

## License

[GNU General Public License v3](COPYING.md).
