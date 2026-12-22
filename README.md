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

## Project architecture

```mermaid
flowchart TD
    user["Terminal in the project directory"] --> cli

    subgraph app["Dev Distrobox"]
        cli["main.rs<br/>Parse and dispatch box commands"]
        project["project.rs<br/>Project identity, ownership and locking"]
        manifest["manifest.rs<br/>Load distrobox.ini"]
        lifecycle["distrobox.rs<br/>Validate, create, enter, stop and remove"]
        snapshots["snapshot.rs<br/>Save, list and verify snapshot images"]
        editor["vscode.rs<br/>Configure and launch the editor"]

        cli --> project
        cli --> manifest
        cli --> lifecycle
        cli -->|snapshot or rollback| snapshots
        cli -->|box code| editor
    end

    project --> claims["Local project claims and locks"]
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

With [`box` installed](#install), run it in the same shell. It creates the
container on first use and enters it. `box` records project ownership for its
lifecycle commands, so a container created directly with Distrobox continues to
be managed with Distrobox.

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
and checks creation, reuse, conflicts, validation, failed or interrupted creation
and retry, argument, stream and exit status forwarding, snapshot isolation,
rollback and VS Code launcher selection.
It needs no container engine. Use the nested engine for real integration checks.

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
binaries. The build script works without GitHub.
