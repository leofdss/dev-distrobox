# Dev Distrobox

Dev Distrobox is a convenience layer over Distrobox and its container engine
(Podman or Docker). `box` uses the standard `distrobox.ini` manifest and creates
ordinary Distrobox containers. You can create and enter the project's environment
with Distrobox directly, without installing Dev Distrobox. See how to
[use Distrobox directly](#use-distrobox-directly) for this repository.

## Install

On Linux, set up Distrobox with Podman or Docker, then install the latest
Dev Distrobox release.

```bash
curl -fsSL https://raw.githubusercontent.com/leofdss/dev-distrobox/main/scripts/install.sh | bash
```

The installer puts `devdistrobox` and the `box` symlink in `~/.local/bin`.
Add this directory to `PATH` if needed. An update can reuse the installer's
`box` symlink. If another file or symlink already uses that name, the installer
preserves it and stops.

## Quick start

Run `box` from the project directory. To create its container, add a
`distrobox.ini` file there. The section name must match the directory name,
and that section must define an `image`. For this example, the directory is
named `my-project`.

```ini
[my-project]
image=docker.io/library/ubuntu:24.04
```

Run `box` from `my-project` to create the container and enter its shell.

```bash
box
```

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
| `box edit <vim\|nvim\|nano> [args...]` | Open a terminal editor inside the project container. |
| `box status` | Print the project container name, selected engine, and status. |
| `box stop` | Stop the project container. |
| `box rm` | Remove the project container. |
| `box rebuild` | Validate and recreate the project container without entering it. |
| `box rebuild --dry-run` | Validate the manifest and print the Distrobox creation plan. |
| `box snapshot` | Save the project container as a local image and print its snapshot key. |
| `box snapshot list` | Print one local snapshot key per line for the current project. |
| `box snapshot rm <key>` | Remove a local snapshot owned by the current project. |
| `box rollback <key>` | Recreate the project container from a local snapshot. |
| `box code [--native\|--flatpak]` | Open the project in VS Code using the project container. |
| `box --help` | Show the command reference. |
| `box --version` | Show the installed version. |

`box` uses the current directory name to select a container in Distrobox. An
existing container with that name is usable whether it was created with `box`
or Distrobox directly. Directories with the same name address the same container
when Distrobox uses the same engine. Distrobox is the only required external
program for the core CLI. The optional `box code` command requires VS Code.

Successful operations return exit status `0`. Invalid command syntax returns
`2`. Dev Distrobox errors report a diagnostic on stderr and return `1`.
Operations delegated to Distrobox can return its failure status. `box -- <command>`
and `box edit` forward the program's exit status after the container is ready.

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
Distrobox. The status field is `missing` if there is no matching container.
Both cases succeed, including in a directory without a manifest.

```bash
box status            # For example, my-project, podman, missing
box rebuild --dry-run # Preview the Distrobox creation plan on stdout
```

Run `box stop` when you are done working, then `box` to start and enter the same
container later. After changing `distrobox.ini`, run `box rebuild` to apply the
new configuration. Use `box rm` to remove the container when you no longer need it.

`box stop` succeeds when the container is missing or already stopped. `box rm`
also succeeds when the container is missing. These commands use the current
Distrobox engine. Existing files under `~/.config/devdistrobox/projects` from
older versions are ignored and can be left in place.

`box rebuild` checks the Distrobox Assemble dry run before removal, then
recreates the container without entering it. It also creates a missing
container. Removal and rebuild delete data in the container writable layer and
preserve the mounted home directory.
The `--dry-run` option validates and prints the creation plan without removing,
creating, or starting the container. The plan format is provided by Distrobox.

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

The engine pauses a running container while taking a snapshot. If the engine
cannot pause containers, as with the nested Podman configuration used for
development, run `box stop` before `box snapshot`.

Pass a full key printed by `box snapshot list` to `box rollback <key>`.
Rollback checks the snapshot and the current project's `distrobox.ini` before
removing the existing container. It uses the current manifest for mounts and
other container settings, with the local snapshot as the image source. A
missing container can also be restored. Rollback replaces the container
writable layer and preserves mounted data. If recreation fails, fix the
reported error and retry with the same key.

Run `box snapshot rm "$key"` to delete a snapshot owned by this project. A
successful deletion is silent. If the engine reports that the snapshot is in
use by a container or another image, the command fails and keeps the snapshot.

## Terminal editors

Run `box edit` from your terminal and choose Vim (`vim`), Neovim (`nvim`), or
Nano (`nano`). The editor runs inside the project container. Its arguments are
passed as given, and the command works with or without a file argument.

```bash
box edit vim README.md
box edit nvim 'notes with spaces.md'
box edit nano
```

Install the editor inside the container using the package names for the image.
For example, a Debian manifest can include `additional_packages="vim neovim nano"`.
If the editor is unavailable inside the container, `box edit` reports its name
on stderr and exits with status `127`.

## VS Code

Run `box code` from the project directory on the Linux host. It uses the
same container as `box`, checks that the project directory is writable by
the Distrobox non-root user, and opens that directory with Dev Containers.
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
needed and initializes the named connection with the Distrobox user. Existing
user settings and connection settings are preserved.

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
fail to find a container that Distrobox created in Podman. See the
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
Distrobox selected. If it already exists, update **Docker Path** in VS Code
when needed. This requirement applies only to `box code`. Terminal commands
such as `box` and `box -- <command>` use Distrobox directly.

## Project architecture

The CLI follows a NestJS-inspired layout using native Rust modules. Each
feature folder exposes its API through `mod.rs`, much like an `index.ts` file.
`main.rs` passes arguments to `cli`. Its `command.rs` parses project operations
and `controller.rs` dispatches them and reports results.

For example, `box rollback <key>` calls `snapshots::rollback` in
`snapshots/service.rs`. The service uses `repository.rs` to find the image,
`manifest.rs` to prepare the configuration and `containers` to recreate the
container. `process.rs` handles shared command output capture.

```mermaid
flowchart TD
    user["Terminal in the project directory"] --> cli

    subgraph app["Dev Distrobox"]
        cli["cli/controller.rs<br/>Dispatch box commands"]
        project["project.rs<br/>Project path and container name"]
        manifest["snapshots/manifest.rs<br/>Prepare rollback manifest"]
        lifecycle["containers/distrobox.rs<br/>Validate, create, enter, stop and remove"]
        snapshots["snapshots/repository.rs<br/>Save, list and verify snapshot images"]
        editor["vscode/editor.rs<br/>Configure and launch the editor"]

        cli --> project
        rollback["snapshots/service.rs<br/>Rollback"] --> manifest
        cli --> rollback
        rollback --> snapshots
        rollback --> lifecycle
        cli --> lifecycle
        cli -->|snapshot| snapshots
        cli -->|box code| editor
    end

    manifest --> config["Project distrobox.ini"]
    lifecycle --> distrobox["Distrobox"]
    distrobox --> engine["Podman or Docker"]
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
and checks creation, reuse of Distrobox containers by name, validation before
rebuild, failed or interrupted creation and retry, argument, stream and exit
status forwarding, snapshot isolation, rollback and VS Code launcher selection.
It needs no container engine.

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

Set `BOX_TEST_TERMINAL_EDITORS=1` with the default Debian image to install Vim,
Neovim, and Nano in the temporary container and test saving a file in each
editor through a pseudo-terminal. This option uses Python 3 on the host.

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
