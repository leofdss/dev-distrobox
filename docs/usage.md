# Usage guide

[Dev Distrobox](../README.md) · [Development guide](development.md)

[VS Code](#vs-code) · [Project manifests](#project-manifests) ·
[Post-install script](#post-install-script) ·
[Container lifecycle](#container-lifecycle) · [Snapshots](#snapshots) · [CLI](#cli)

## VS Code

Run `box code` from the project directory on the Linux host. It uses the
same container as `box`, checks that the project directory is writable by
the container's non-root user, and opens that directory with Dev Containers.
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
helper in that directory. [Dev Containers Git credential sharing](https://code.visualstudio.com/remote/advancedcontainers/sharing-git-credentials).

On the first connection, Dev Containers asks whether you trust the container.
Confirm in VS Code if you trust the container's origin.

### Verify the connection

The VS Code remote indicator shows the container. In the integrated terminal,
`pwd` should show the project directory and `id -u` should report a non-root
user. To inspect the editor processes on the host, run `code --status` or
`flatpak run com.visualstudio.code --status`.
[VS Code command-line reference](https://code.visualstudio.com/docs/configure/command-line).

### Container extensions

`box code` installs the workspace's recommended VS Code extensions in the
project container's VS Code Server, where Dev Containers runs remote
extensions. Recommendations come from the `"recommendations"` array in
`.vscode/extensions.json`; other entries such as `"unwantedRecommendations"`
are ignored. A project without that file installs no container extensions.

```json
{
  "recommendations": [
    "rust-lang.rust-analyzer",
    "fill-labs.dependi"
  ]
}
```

When the container already has a VS Code Server, `box code` installs the
missing recommendations before opening the editor. On the first connection it
opens the editor, waits up to 60 seconds for the VS Code Server to start, then
installs the missing recommendations. Each new identifier is passed to
`code-server --install-extension`. Extensions already listed by
`code-server --list-extensions` are left unchanged.

Installing extensions is a convenience, never a prerequisite for opening VS
Code. A missing `.vscode/extensions.json` installs nothing. Invalid JSON, a
missing VS Code Server, and extension installation failures print a warning to
stderr and still open the editor successfully. The host editor profile is not
changed beyond the settings and Dev Containers extension described above.
Installed extensions live in the container's `~/.vscode-server/extensions`
directory. Recreating a container with `box rebuild` removes extensions stored
only in the container filesystem.

### Podman and Dev Containers

Dev Containers chooses its executable through the VS Code user setting
**Docker Path** (`dev.containers.dockerPath`), which defaults to `docker`.
`box code` tells the extension which container to open. The extension uses the
shared VS Code setting to choose how to reach it, so it may look in Docker and
fail to find a container created in Podman. [VS Code documentation for Podman](https://code.visualstudio.com/remote/advancedcontainers/docker-options).

For native VS Code with Podman, add the following property to your user
`settings.json` object.

```json
{
  "dev.containers.dockerPath": "podman"
}
```

For Flatpak, set **Docker Path** to the full path of `devdistrobox-podman`
under `~/.var/app/com.visualstudio.code/config/Code/User`. `box code` creates
this launcher to call Podman on the host. For Docker, it creates
`devdistrobox-docker` in the same directory. For example, with the user
`alice`:

```json
{
  "dev.containers.dockerPath": "/home/alice/.var/app/com.visualstudio.code/config/Code/User/devdistrobox-podman"
}
```

If an existing `settings.json` still selects `"podman"` (for example after
migrating from native VS Code), Dev Containers fails inside the Flatpak
sandbox with `spawn podman ENOENT` in its `remoteContainers` log, because the
sandbox `PATH` does not include host Podman. `box code` preserves existing
settings, so update **Docker Path** to the launcher's absolute path and retry.
The same applies to `"docker"` with Docker on Flatpak: use
`devdistrobox-docker` instead.

If the user `settings.json` is missing, `box code` creates it with the engine
used by the backend. If it already exists, update **Docker Path** in VS Code
when needed. This requirement applies only to `box code`. Terminal commands
such as `box` and `box -- <command>` use the selected backend directly.

## Project manifests

The project directory name must start with an ASCII letter or digit and contain
only ASCII letters, digits, underscores, dots or hyphens.

### Choose a backend

`box init` offers the first installed backend, in Distrobox then Toolbx order.
If neither is installed, it suggests Distrobox. It reports whether the selected
executable is available. You can generate a manifest before installing its
backend. Init preserves any existing manifest. Edit the file if you add or
remove host devices.

The global option `--backend distrobox` or `--backend toolbx` selects the
runtime explicitly. Without that option, a standalone `toolbox.conf` selects
Toolbx. A first-line backend comment selects the runtime when there is only a
`distrobox.ini`. A legacy INI marked for Toolbx keeps selecting Toolbx during
migration. In other cases, including projects with both current manifests,
`box` looks on `PATH` for `distrobox` first, then `toolbox`. A runtime selected
explicitly or by the manifest must be installed.

`box status`, `box rebuild --dry-run`, and `box preflight` print the selected
backend, manifest, and selection reason on a line such as:

```text
backend: toolbx (manifest toolbox.conf; automatic fallback: distrobox is unavailable on PATH)
```

The status line remains the first line of `box status`, and the dry-run creation
plan or command follows the selection line. When an explicit or manifest-selected
runtime is missing, the command fails and names the executable and any installed
alternative.

```bash
box --backend toolbx status
box --backend distrobox -- pwd
```

`box` uses the name of the canonical project directory to select a container
managed by the chosen backend. Directories with the same name select the same
container when they use the same backend and engine. Podman shares its
container namespace across both backends in the same storage. An existing
container can be entered without a manifest by selecting its backend.

### Distrobox

Distrobox Assemble reads `distrobox.ini` and selects the section matching the
project directory name. For a directory named `my-project`, use a section
like this one. [Distrobox Assemble documentation](https://distrobox.it/usage/distrobox-assemble/),
[Ubuntu Dev Containers image](https://github.com/devcontainers/images/tree/main/src/base-ubuntu).

```ini
[my-project]
image=mcr.microsoft.com/devcontainers/base:ubuntu26.04
additional_flags="--device /dev/dri --device /dev/accel"
```

`box init` detects GPU and NPU vendors from `/sys/class/drm` and
`/sys/class/accel` and checks the host device paths before writing flags:

- Intel, AMD and other DRM GPUs map `/dev/dri` when present.
- AMD GPUs also map `/dev/kfd` when present for compute runtimes.
- NPUs map `/dev/accel` when present.
- The proprietary NVIDIA driver uses `nvidia=true`, which binds host NVIDIA
  user-space drivers without requiring a system-wide CDI specification or the
  NVIDIA Container Toolkit. Hybrid systems combine it with `--device` flags for
  the other accelerators. NVIDIA with `nouveau` uses `/dev/dri` instead.

Paths are added only when present when `init` runs, because container creation
fails when a requested device path is missing. The device flags work with
Distrobox on Podman or Docker. On rootless Podman, Distrobox already preserves
supplementary groups for group-owned device nodes.

### Toolbx

`box` reads `toolbox.conf` from the project directory and passes the `image`
setting from `[general]` to `toolbox create`. Use a registry-qualified or
`localhost/` image built for Toolbx. The project adapter supports `image` and
uses Toolbx's host mounts. The Toolbx executable itself looks for its user
configuration under `$XDG_CONFIG_HOME/containers`.
[Toolbx configuration manual](https://github.com/containers/toolbox/blob/main/doc/toolbox.conf.5.md),
[Toolbx images](https://github.com/toolbx-images/images).

```toml
[general]
image = "quay.io/toolbx/ubuntu-toolbox:26.04"
```

Use a Toolbx-compatible image. On hosts where `/home` is a symlink to
`/var/home`, the image's `/home` directory must be empty. The default Distrobox
image contains `/home/vscode`.
[Toolbx image requirements](https://containertoolbx.org/doc/#requirements).

Toolbx bind-mounts the host `/dev`, which exposes GPU and NPU device nodes.
Toolbx also generates the NVIDIA Container Device Interface itself while
entering or running a container, so proprietary NVIDIA users do not need extra
manifest flags or a system-wide CDI file (Toolbx 0.0.99.6 and newer). Generated
`toolbox.conf` files include comments naming detected accelerators and no device
flags. For a Toolbx project initialized by an older version, run
`box init --backend toolbx` and copy any custom image from the old manifest into
the `image` setting in `[general]`. Toolbx creation accepts the legacy INI when
`toolbox.conf` is absent. When both are present and Toolbx is selected,
`toolbox.conf` supplies the image.

## Post-install script

When the project root contains a regular file named `box_post_install.sh`, both
backends run it with `sh` inside the container after a successful creation or
rebuild. Review the script before approving it. From an interactive terminal,
`box` shows the path and asks whether you trust the script and want to run it.
Answer `y` or `yes` to continue. Pressing Enter or declining cancels the
operation before the container changes. Each creation or rebuild needs its own
approval.

The script runs from the project directory as the container user and does not
need the executable permission bit. Use `sudo` for system package installation.

```sh
#!/bin/sh
set -eu
sudo apt-get update
sudo apt-get install --yes cargo
```

Pass `--allow-post-install` to approve the script without a prompt. This option
is required if standard input or standard error is redirected, including when
you pipe input to a command inside the container.

```sh
box --allow-post-install
box --allow-post-install -- cargo test
box code --allow-post-install
box rebuild --allow-post-install
```

Entering or running a command in an existing container reuses it as it is.
Dry runs and snapshot rollbacks also skip the script and the prompt.

If the script fails, its exit status is returned and the pending shell, command
or VS Code launch does not start. The container is kept. Fix the script, then
run `box -- sh ./box_post_install.sh` to retry inside the existing container.
The hook receives no standard input and its output goes to standard error, so a
forwarded command retains its original standard input and standard output.

The same file can be invoked on the host with `sh box_post_install.sh` when its
commands are appropriate there. Automatic post-install execution itself happens
only inside the project container.

## Container lifecycle

`box status` prints the container name, engine and status as a tab-separated
first line, then the selected manifest and selection reason on a second line. It
reports `missing` when the selected backend has no matching container. Both
outcomes succeed, including in a directory without a manifest.

```bash
box status
box rebuild --dry-run
```

`box rebuild --dry-run` prints the same selection line before the creation plan
or Toolbx command. Scripts that consume the preview can read the last line as
the plan or command.

Run `box stop` to stop the project container and `box` to enter it again.
`box stop` also succeeds for a stopped or missing container. `box rm` removes
the project container and succeeds if it is already missing. Older project
records under `~/.config/devdistrobox/projects` can be left in place.

Run `box rebuild` after changing the selected manifest. Rebuild validates the
configuration before removal and recreates the container without opening an
interactive shell. If the project has a post-install script, approve it at the
prompt or pass `--allow-post-install` after reviewing it. Rebuild can also
create a missing container.
Removal and rebuild delete the container's writable layer and preserve mounted
directories.

- Distrobox validates the plan generated by Assemble and prints it for
  `box rebuild --dry-run`.
- Toolbx validates the TOML and prints the creation command for
  `box rebuild --dry-run`. During a real rebuild, it checks for the image
  locally and downloads it if needed before removing the existing container.

A dry run leaves container state and images as they are.

### Preflight

`box preflight [device...]` reports the selected backend, engine, engine access,
container state, and each specified device path on the host and inside the
container. It does not create or modify containers.

```bash
box preflight /dev/dri/renderD128 /dev/accel/accel0
```

Each device line distinguishes a missing path, a successful read/write open as the
active user, and a path that rejects a read/write open. For example:

```text
device /dev/dri/renderD128: host present, open ok; container missing (container cannot see this path)
device /dev/accel/accel0: host present, open ok; container present, open failed: Permission denied
```

If the engine cannot be contacted, preflight reports `engine access failed` with
the original engine error and reports the container state as `unknown`. The
command succeeds when the engine is reachable, the container is running, and
every specified device path opens for reading and writing on the host and inside
the container. It returns `1` otherwise. Installing device drivers and runtime
libraries remains the responsibility of the selected distribution.

When Podman reports a read-only or permission-denied runtime directory, such as
`chmod /run/user/1000/libpod: read-only file system`, Dev Distrobox returns a
distinct `container engine access failed` diagnostic and keeps the original
engine error text. Other failed command output also includes the captured
stderr.

## Snapshots

Run `box snapshot` after creating the project container, then use
`box snapshot list` to find its key again. A key is the full local image ID
as 64 lowercase hexadecimal characters. Images are stored by the Podman or Docker
engine used by the selected backend and are scoped to the project's canonical
directory. Listing also works after removing the project container.

To save the current state in a shell variable and restore it later in the same
shell, run `key=$(box snapshot)` and then `box rollback "$key"` when ready.

A snapshot captures the container filesystem. Mounted directories, including
the project and home directories, are stored separately. Snapshot images are
untagged, so engine image pruning can remove them.

The engine pauses a running container while taking a snapshot. If the engine
cannot pause containers, as with the nested Podman configuration used for
development, run `box stop` before `box snapshot`.

Pass a full key printed by `box snapshot list` to `box rollback <key>`.
Rollback checks the snapshot and the project's runtime manifest before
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

## CLI

| Command | Behavior |
| --- | --- |
| `box code [--native\|--flatpak]` | Open the project in VS Code using the project container and install its recommended extensions. |
| `box` | Enter the project's container. Create it from the runtime's manifest when needed. |
| `box -- <command> [args...]` | Run a command inside the project's container. |
| `box init [--backend distrobox\|toolbx]` | Create an Ubuntu manifest for the selected backend and report executable availability. Prompt when the option is omitted. |
| `box status` | Print the project container name, selected engine, status, selected manifest, and selection reason. |
| `box stop` | Stop the project container. |
| `box rm` | Remove the project container. |
| `box rebuild` | Validate and recreate the project container without opening an interactive shell. |
| `box rebuild --dry-run` | Validate the manifest, report the backend selection, and print the creation plan on separate lines. |
| `box preflight [device...]` | Check backend selection, engine access, container state, and host and container device access. |
| `box snapshot` | Save the project container as a local image and print its snapshot key. |
| `box snapshot list` | Print one local snapshot key per line for the current project. |
| `box snapshot rm <key>` | Remove a local snapshot owned by the current project. |
| `box rollback <key>` | Recreate the project container from a local snapshot. |
| `box --help`, `box -h` | Show the command reference. |
| `box --version`, `box -V` | Show the installed version. |

### Exit status and output

Successful operations return exit status `0`. Invalid command syntax returns
`2`. Dev Distrobox errors report a diagnostic on stderr and return `1`.
Operations delegated to a backend can return its failure status. `box -- <command>`
forwards the program's exit status after the container is ready. For example,
run `box -- nvim README.md` if Neovim is installed in the container.

When `box -- <command>` creates the container, creation messages go to stderr
so the command can use stdout. Tests with Distrobox 1.8.2.5 and Podman verified
arguments with spaces, empty arguments and binary stdin. In that environment,
Podman replaced a non-UTF-8 argument byte with the Unicode replacement character.
