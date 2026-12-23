# Dev Distrobox

Dev Distrobox runs a development container for the current project using Distrobox
with Podman or Docker, or [Toolbx](https://containertoolbx.org/) with Podman. The
project configuration lives in `distrobox.ini`. See how to
[use Distrobox directly](#use-distrobox-directly) for this repository.

## Install

On Linux, install Distrobox or Toolbx and its container engine, then install
the latest Dev Distrobox release.

```bash
curl -fsSL https://raw.githubusercontent.com/leofdss/dev-distrobox/main/scripts/install.sh | bash
```

The installer puts `devdistrobox` and the `box` symlink in `~/.local/bin`.
Add this directory to `PATH` if needed. An update can reuse the installer's
`box` symlink. If another file or symlink already uses that name, the installer
preserves it and stops.

## Quick start

From the project directory, generate `distrobox.ini` and start a container.

```bash
box init
box
```

At the prompt, choose Distrobox or Toolbx. Press Enter to accept the suggested
backend. Distrobox takes priority if both are installed. On Fedora Silverblue, use
the preinstalled Toolbx. [Toolbx installation documentation](https://containertoolbx.org/install/).

For a script, choose one of these commands.

```bash
box init --backend distrobox
box init --backend toolbx
```

The manifest records the chosen backend and uses the directory name for its
section. Distrobox uses `mcr.microsoft.com/devcontainers/base:ubuntu24.04`.
Toolbx uses `quay.io/toolbx/ubuntu-toolbox:24.04`. With an explicit backend,
you can generate the manifest before installing it. Init preserves an existing
`distrobox.ini`.

Back in the host shell, run a single command inside the container or open
the project in VS Code.

```bash
box -- pwd    # Run a command inside the container
box code      # Open the project in VS Code
```

## CLI

| Command | Behavior |
| --- | --- |
| `box` | Enter the project's container. Create it from `distrobox.ini` when needed. |
| `box -- <command>` | Run a command inside the project's container. |
| `box init [--backend distrobox\|toolbx]` | Create an Ubuntu manifest for the selected backend. Prompt when the option is omitted. |
| `box status` | Print the project container name, selected engine, and status. |
| `box stop` | Stop the project container. |
| `box rm` | Remove the project container. |
| `box rebuild` | Validate and recreate the project container without entering it. |
| `box rebuild --dry-run` | Validate the manifest and print the creation plan. |
| `box snapshot` | Save the project container as a local image and print its snapshot key. |
| `box snapshot list` | Print one local snapshot key per line for the current project. |
| `box snapshot rm <key>` | Remove a local snapshot owned by the current project. |
| `box rollback <key>` | Recreate the project container from a local snapshot. |
| `box code [--native\|--flatpak]` | Open the project in VS Code using the project container. |
| `box --help` | Show the command reference. |
| `box --version` | Show the installed version. |

`box` reads the backend from the first-line comment written by `box init`.
In projects without that comment, `box` uses Distrobox if it is on `PATH` and
otherwise looks for the Toolbx executable, `toolbox`. Pass `--backend distrobox`
or `--backend toolbx` before the command to override the selection.

```bash
box --backend toolbx status
box --backend distrobox -- pwd
```

`box` uses the current directory name to select an existing container managed
by that backend. Directories with the same name select the same container when
they use the same backend and engine. Podman keeps container names unique
across both backends in the same storage. The optional `box code` command
requires VS Code.

Successful operations return exit status `0`. Invalid command syntax returns
`2`. Dev Distrobox errors report a diagnostic on stderr and return `1`.
Operations delegated to a backend can return its failure status. `box -- <command>`
forwards the program's exit status after the container is ready. For example,
run `box -- nvim README.md` if Neovim is installed in the container.

## Project manifest

The directory name must start with an ASCII letter or digit and contain only
ASCII letters, digits, underscores, dots or hyphens. Distrobox Assemble reads
`distrobox.ini` and selects the section named after the directory. An existing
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

Run `box status` from a project directory to inspect its container. It prints
one tab-separated line with the container name, engine, and status reported by
the backend. The status field is `missing` if there is no matching container.
Both cases succeed, including in a directory without a manifest.

```bash
box status            # For example, my-project, podman, missing
box rebuild --dry-run # Preview the Distrobox creation plan on stdout
```

Run `box stop` when you are done working, then `box` to start and enter the same
container later. After changing `distrobox.ini`, run `box rebuild` to apply the
new configuration. Use `box rm` to remove the container when you no longer need it.

`box stop` succeeds when the container is missing or already stopped. `box rm`
also succeeds when the container is missing. These commands use the selected
backend’s engine. Existing files under `~/.config/devdistrobox/projects` from
older versions are ignored and can be left in place.

`box rebuild` checks the Distrobox Assemble dry run before removal, then
recreates the container without entering it. It also creates a missing
container. Removal and rebuild delete data in the container writable layer and
preserve the mounted home directory.
The `--dry-run` option validates and prints the creation plan without removing,
creating, or starting the container. Distrobox supplies its own plan format.

### Toolbx

Toolbx uses Podman and accepts one setting, `image`, in the named section of
`distrobox.ini`. Use a registry-qualified or `localhost/` image. For Toolbx,
use an image built for Toolbx. For example, `box init --backend toolbx`
generates this manifest in `my-project`.

```ini
# devdistrobox backend: toolbx
[my-project]
image=quay.io/toolbx/ubuntu-toolbox:24.04
```

Run `box` from `my-project`. An existing Toolbx container of
the same name can be used without a manifest. Toolbx controls host mounts,
and the adapter rejects Distrobox-specific settings such as `home`, `volume`
and `additional_packages` in the project section.

With Toolbx, `box rebuild --dry-run` validates the manifest and prints the
creation command. A real rebuild checks that the new image is available locally
or downloads it before removing the current container.
See the [Toolbx image documentation](https://github.com/toolbx-images/images) for compatible images.

## Snapshots

Run `box snapshot` after creating the project container, then use
`box snapshot list` to find its key again. A key is the full local image ID
as 64 lowercase hexadecimal characters. Images are stored by the Podman or Docker
engine used by the selected backend and are scoped to the project's canonical
directory.
Listing also works after removing the project container.

To save the current state in a shell variable and restore it later in the same
shell, run `key=$(box snapshot)` and then `box rollback "$key"` when ready.

A snapshot captures the container filesystem. Mounted directories, including
the project and home directories, are stored separately. Snapshot images are
untagged, so engine image pruning can remove them.

The engine pauses a running container while taking a snapshot. If the engine
cannot pause containers, as with the nested Podman configuration used for
development, run `box stop` before `box snapshot`.

Pass a full key printed by `box snapshot list` to `box rollback <key>`.
Rollback checks the snapshot and the current project's `distrobox.ini` before
removing the existing container. Distrobox uses the current manifest for mounts
and other container settings.
Toolbx uses its standard host integration. Both use the local snapshot as the
image source. Use the same backend for creating and restoring a snapshot. A
missing container can also be restored. Rollback replaces the container
writable layer and preserves mounted data. If recreation fails, fix the
reported error and retry with the same key.

Run `box snapshot rm "$key"` to delete a snapshot owned by this project. A
successful deletion is silent. If the engine reports that the snapshot is in
use by a container or another image, the command fails and keeps the snapshot.

## VS Code

Run `box code` from the project directory on the Linux host. It uses the
same container as `box`, checks that the project directory is writable by
the container’s non-root user, and opens that directory with Dev Containers.
By default, it uses the host `code` command and tries Flatpak
(`com.visualstudio.code`) if `code` is missing. Pass one option to select a
specific installation. If that installation is unavailable, the command fails
with a diagnostic.

```bash
box code --native
box code --flatpak
```

`box code` uses the same VS Code installation and user data as a normal launch
of `code .` or the Flatpak app. It installs the Dev Containers extension if
needed and initializes the named connection with the container user. Existing
user settings and connection settings are preserved. When the container shares
the host home directory, Dev Containers can update the global Git credential
helper in that directory.

On the first connection, Dev Containers asks whether you trust the container.
Confirm in VS Code if you trust the container's origin.

To verify a first connection, run one of the two commands above from the host
and confirm the window opens the intended project with a container shown in
the remote indicator. Open the integrated terminal and check that `pwd` is the
project directory and `id -u` reports a non-root user. Repeat with the other
installation. Run `code --status` for native VS Code or
`flatpak run com.visualstudio.code --status` for Flatpak to see the remote
container and folder from the host terminal.

### Podman and Dev Containers

Dev Containers chooses its executable through the VS Code user setting
**Docker Path** (`dev.containers.dockerPath`), which defaults to `docker`.
`box code` tells the extension which container to open. The extension uses the
shared VS Code setting to choose how to reach it, so it may look in Docker and
fail to find a container created in Podman. See the
[VS Code documentation for Podman](https://code.visualstudio.com/remote/advancedcontainers/docker-options).

For native VS Code with Podman, add this entry to your user `settings.json`.

```json
"dev.containers.dockerPath": "podman"
```

For Flatpak, set **Docker Path** to the full path of `devdistrobox-podman`
under `~/.var/app/com.visualstudio.code/config/Code/User`. `box code` creates
this launcher to call Podman on the host. For Docker, it creates
`devdistrobox-docker` in the same directory.

If the user `settings.json` is missing, `box code` creates it with the engine
used by the backend. If it already exists, update **Docker Path** in VS Code
when needed. This requirement applies only to `box code`. Terminal commands
such as `box` and `box -- <command>` use the selected backend directly.

## Project architecture

The CLI follows a NestJS-inspired layout using native Rust modules. Each
feature folder exposes its API through `mod.rs`, much like an `index.ts` file.
`main.rs` passes arguments to `cli`. Its `command.rs` parses project operations
and `controller.rs` dispatches them and reports results.

For example, `box rollback <key>` calls `snapshots::rollback` in
`snapshots/service.rs`. The service uses `repository.rs` to find the image and
calls the selected adapter to recreate the container. `process.rs` handles
shared command output capture. The adapters handle their manifest rules in
`distrobox_manifest.rs` and `toolbx_manifest.rs`.

```mermaid
flowchart TD
    user["Terminal in the project directory"] --> cli

    subgraph app["Dev Distrobox"]
        cli["cli/controller.rs<br/>Dispatch box commands"]
        project["project.rs<br/>Project path and container name"]
        lifecycle["containers::Backend<br/>Select and call the container adapter"]
        snapshots["snapshots/repository.rs<br/>Save, list and verify snapshot images"]
        editor["vscode/editor.rs<br/>Configure and launch the editor"]

        cli --> project
        rollback["snapshots/service.rs<br/>Rollback"]
        cli --> rollback
        rollback --> snapshots
        rollback --> lifecycle
        cli --> lifecycle
        cli -->|snapshot| snapshots
        cli -->|box code| editor
    end

    lifecycle --> config["Project distrobox.ini"]
    lifecycle --> distrobox["Distrobox"]
    lifecycle --> toolbx["Toolbx"]
    distrobox --> engine["Podman or Docker"]
    toolbx -->|Podman| engine
    snapshots -->|direct image operations| engine
    engine --> container["Project container"]
    editor --> vscode["Host VS Code with Dev Containers"]
    vscode -.->|attaches to| container
```

## Develop

Use a Linux host with rootless Podman and Distrobox. This setup was tested with
Distrobox 1.8.2.5. The image includes VS Code, Distrobox, Podman, the pinned Rust
toolchain and the release cross-compilers. Run these commands from a checkout
named `dev-distrobox` to match the section in [distrobox.ini](distrobox.ini).

Build the image before creating the container. Podman reads the
[Containerfile](Containerfile) and tags the resulting image with the local name
used by `image=` in `distrobox.ini`. Both workflows below use that same image.

```bash
export DBX_CONTAINER_MANAGER=podman
timeout 600 podman build --tag localhost/dev-distrobox-dev:local . </dev/null
```

### Use Distrobox directly

In the same shell, create the container and enter it.

```bash
distrobox assemble create --file distrobox.ini --name dev-distrobox
distrobox enter dev-distrobox
```

On later visits, run `distrobox enter dev-distrobox` from the checkout with
Podman selected. The manifest, image and container work with Distrobox alone.

### Use `box`

With [`box` installed](#install), run it in the same shell. It enters the
existing `dev-distrobox` container or creates it from `distrobox.ini` on first use.

```bash
box
```

### Development architecture

```mermaid
flowchart TD
    subgraph host["Linux host"]
        checkout["Dev Distrobox checkout<br/>Containerfile and distrobox.ini"]
        hostBox["box"]
        hostDistrobox["Distrobox"]
        hostPodman["Rootless Podman"]
        image["Local development image"]
        checkout -->|distrobox.ini| hostBox
        checkout -->|podman build| image
        hostBox --> hostDistrobox --> hostPodman
    end

    subgraph dev["Development container"]
        editor["VS Code"]
        tools["Rust toolchain, Git and cross-compilers"]
        nestedBox["box built from the checkout"]
        nestedDistrobox["Distrobox"]
        nestedPodman["Nested rootless Podman"]
        nestedBox --> nestedDistrobox --> nestedPodman
    end

    image -->|image for| dev
    hostPodman -->|starts| dev
    checkout -.->|shared files| dev
    hostBox -.->|box -- code .| editor
    nestedPodman -->|starts| project["Second project's container"]
```

The container opens in the checkout. It uses
`~/.local/share/devdistrobox/development-home` for editor settings and nested
Podman storage. Run this command from the checkout in a graphical Linux
session to open the VS Code installed in the container.

```bash
box -- env -u VSCODE_IPC_HOOK_CLI code .
```

Install Rust Analyzer in this editor with the following command.

```bash
box -- env -u VSCODE_IPC_HOOK_CLI code --install-extension rust-lang.rust-analyzer
```

After changing the `Containerfile` or a file it copies, rerun the image build.
To apply a new image or a manifest change, recreate the container with
`box rebuild` or, for the direct workflow,
`distrobox assemble create --file distrobox.ini --name dev-distrobox --replace`.
The checkout and editor profile persist across rebuilds.

From the container shell, use the nested Podman and Distrobox to test the CLI
against a second project's manifest.

Run the checks twice from the container shell.

```bash
timeout 600 ./scripts/check.sh </dev/null
timeout 600 ./scripts/check.sh </dev/null
cargo run --locked --offline -- --version
```

Run the simulated project container checks separately.

```bash
timeout 600 ./scripts/check-project-container.sh </dev/null
```

This Bash script builds offline, uses an isolated temporary HOME and fake Distrobox,
and checks creation, reuse of containers by name, validation before
rebuild, failed or interrupted creation and retry, argument, stream and exit
status forwarding, snapshot isolation, rollback and VS Code launcher selection.
It also checks manifest initialization, backend selection and Toolbx lifecycle
commands using simulated Toolbx and Podman. It needs no container engine.

Run the real integration check separately against the engine selected by
Distrobox. It creates a temporary project, uses a disposable Debian container
by default, and removes its test resources on exit. Distrobox may need network
access to initialize the image on its first start.

```bash
DBX_CONTAINER_MANAGER=podman timeout 600 ./scripts/check-real-container.sh </dev/null
DBX_CONTAINER_MANAGER=docker timeout 600 ./scripts/check-real-container.sh </dev/null
```

Use the Podman command inside the development container to exercise nested
Podman. The script takes a snapshot of a stopped container by default. To test
a running snapshot on a host with cgroups support, set
`BOX_TEST_SNAPSHOT_MODE=running`. Set `BOX_TEST_IMAGE` to use another
Distrobox-compatible image with a writable `/var/tmp` inside the container.
Pass a binary path as the first argument to test an existing build.

See [TODO.md](TODO.md) for the roadmap to 1.0.0.

## Build from source

Run `./scripts/release.sh` in the development container to build static Linux
binaries for x86-64, ARM64 and RISC-V 64 in `dist/`. Pass one or more architecture
names (`x86_64`, `aarch64`, `riscv64`) to select the output. The script also runs on
Linux with the pinned Rust toolchain, the target standard libraries and the
matching GNU C cross-compilers and libc development packages.

Install a local build.

```bash
./scripts/install.sh "./dist/devdistrobox-linux-$(uname -m)"
```

## Release

Develop on a branch and release from `main`. Push a version tag that matches
`Cargo.toml`, such as `v0.1.0`. In GitHub Actions, start **Release** manually
and enter that tag. The workflow builds the tagged source and publishes the three
binaries. A tag such as `v1.0.0-rc.1` produces a GitHub pre-release. The default
installer follows the latest stable release. The build script works without GitHub.

## License

See [COPYING.md](COPYING.md) for the GNU General Public License, version 3.
