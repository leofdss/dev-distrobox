# Development guide

[Dev Distrobox](../README.md) · [Usage guide](usage.md) · [Agent instructions](../AGENTS.md)

[Development container](#development-container) · [Run checks](#run-checks) ·
[Build from source](#build-from-source) · [Release](#release) ·
[Project architecture](#project-architecture)

## Development container

Use a Linux x86-64 or ARM64 host with rootless Podman, Toolbx and Dev Distrobox
v1.4.0 or newer. From a checkout named `dev-distrobox`, review
[`box_post_install.sh`](../box_post_install.sh), then run:

```bash
box --allow-post-install
```

Toolbx uses the Ubuntu image in [toolbox.conf](../toolbox.conf). The script needs
network access to install VS Code, Distrobox, nested Podman, the pinned Rust
toolchain and the release cross-compilers, and to fetch the locked Cargo
dependencies. Use `box` to enter the container on later visits.

To set up the same environment directly with Toolbx, run these commands from
the checkout:

```bash
toolbox create --image quay.io/toolbx/ubuntu-toolbox:26.04 dev-distrobox
toolbox run --container dev-distrobox sh ./box_post_install.sh
toolbox enter dev-distrobox
```

Toolbx shares your host home and opens in the current directory. The development
setup keeps nested Podman storage under
`~/.local/share/devdistrobox/development-home/.local/share/toolbx-containers`.
Use the development VS Code profile from the checkout in a graphical session.

```bash
profile="$HOME/.local/share/devdistrobox/development-home"
box -- env -u VSCODE_IPC_HOOK_CLI code --user-data-dir "$profile/.config/Code" --extensions-dir "$profile/.vscode/extensions" .
```

Install Rust Analyzer in that profile with the following command.
The setup puts the pinned Cargo and rustc on `PATH` and installs `rust-src`
for standard library navigation.

```bash
profile="$HOME/.local/share/devdistrobox/development-home"
box -- env -u VSCODE_IPC_HOOK_CLI code --user-data-dir "$profile/.config/Code" --extensions-dir "$profile/.vscode/extensions" --install-extension rust-lang.rust-analyzer
```

Run `box rebuild --allow-post-install` to switch an existing development
container to the base image or to recreate it with the current setup. The
checkout, editor profile and nested Podman storage live in directories shared
with the host.

From the development container, use its nested Podman and Distrobox to test the
CLI against a second project's manifest.

## Run checks

Use the development container's pinned Rust toolchain. If `Cargo.lock` changes,
run `timeout 600 cargo fetch --locked </dev/null` inside the container.
Then run the checks twice.

```bash
timeout 600 ./scripts/check.sh </dev/null
timeout 600 ./scripts/check.sh </dev/null
cargo run --locked --offline -- --version
```

Run the simulated project container checks separately.

```bash
timeout 600 ./scripts/check-project-container.sh </dev/null
```

This Bash script builds offline and uses a temporary home and simulated
Distrobox, Toolbx and Podman. It checks both manifest formats, runtime selection,
backend availability warnings, detected accelerator comments and flags,
preflight diagnostics, engine errors, container reuse, rebuild validation,
post-install execution and failure handling, command forwarding, snapshots,
rollback, installer conflicts and VS Code launcher selection.

Run the real Distrobox checks from the host checkout after building
`target/debug/devdistrobox`. Choose an engine that the host user can access.
The script creates a disposable Debian container by default and removes its
test resources on exit. The first start may need network access.

```bash
DBX_CONTAINER_MANAGER=podman timeout 600 ./scripts/check-real-container.sh ./target/debug/devdistrobox </dev/null
DBX_CONTAINER_MANAGER=docker timeout 600 ./scripts/check-real-container.sh ./target/debug/devdistrobox </dev/null
```

The Podman command also works inside the development container to exercise
nested Podman. The script takes a snapshot of a stopped container by default.
To test a running snapshot on a host with cgroups support, set
`BOX_TEST_SNAPSHOT_MODE=running`. Set `BOX_TEST_IMAGE` to choose another
Distrobox-compatible image with a writable `/var/tmp`. Omitting the binary path
builds it with the current Rust toolchain before the test.

To check Toolbx on a host with Toolbx and Podman installed, run this smoke test
from the checkout after the simulated checks have built `target/debug/devdistrobox`.
It creates an Ubuntu container in a temporary project, checks the post-install
hook, previews a rebuild and removes its test resources.

```bash
(
    set -e
    binary="$PWD/target/debug/devdistrobox"
    work=$(mktemp -d "$PWD/target/toolbx-check.XXXXXXXX")
    cd "$work"
    trap '"$binary" --backend toolbx rm </dev/null; cd /; rm -rf -- "$work"' EXIT
    "$binary" init --backend toolbx
    cat > box_post_install.sh <<'EOF'
#!/bin/sh
set -eu
printf '%s\n' "$PWD" > post-install-ran
EOF
    timeout 180 "$binary" --allow-post-install -- sh -c '. /etc/os-release; test "$ID:$VERSION_ID" = ubuntu:26.04' </dev/null
    test "$(cat post-install-ran)" = "$work"
    "$binary" rebuild --dry-run
)
```

See [TODO.md](../TODO.md) for the roadmap to 1.0.0.

## Build from source

Use the pinned Rust toolchain and a C compiler for a local Linux build. From
the checkout, fetch the locked dependencies and build for the current host.

```bash
timeout 600 cargo fetch --locked </dev/null
timeout 600 cargo build --locked --offline --release </dev/null
```

Run the installer on the host where you use `box`.

```bash
./scripts/install.sh ./target/release/devdistrobox
```

For statically linked release binaries, run the release script from the
development container after preparing the toolchain and dependencies under
[Run checks](#run-checks).

```bash
timeout 600 ./scripts/release.sh </dev/null
```

The script writes x86-64, ARM64 and RISC-V 64 binaries to `dist/`. Pass one or
more of `x86_64`, `aarch64` and `riscv64` to build selected targets. Outside the
development container, install the pinned Rust toolchain, the target standard
libraries and the matching GNU C cross-compilers and libc development packages.

To install the matching static binary on the host, run the following command.

```bash
./scripts/install.sh "./dist/devdistrobox-linux-$(uname -m)"
```

## Release

Develop on a branch and merge into `main`. Push `main` and a version tag on a
commit reachable from `main` matching the version in `Cargo.toml`. Pushing the
tag starts the **Release** workflow automatically; tags that are not on `main`
or do not match the documented format are rejected. It fetches the locked
dependencies, checks the tagged source and publishes the three binaries. A tag
such as `v1.0.0-rc.2` publishes a GitHub pre-release. The default installer
follows the latest stable release. [Release workflow](../.github/workflows/release.yml).

## Project architecture

The CLI follows a NestJS-inspired layout using native Rust modules. Each
feature folder exposes its API through `mod.rs`, much like an `index.ts` file.
`main.rs` passes arguments to `cli`. Its `command.rs` parses project operations
and `controller.rs` dispatches them and reports results. `hardware/plan.rs`
classifies GPUs and NPUs using the shared types in `hardware/model.rs`, while
`hardware/detect.rs` reads host facts. `preflight/service.rs` checks engine and
host/container device access. `vscode/editor.rs` configures and opens host VS
Code, `vscode/recommendations.rs` reads `.vscode/extensions.json`, and
`vscode/extensions.rs` installs recommended extensions through the project
container's VS Code Server.

For example, `box rollback <key>` calls `snapshots::rollback` in
`snapshots/service.rs`. The service uses `repository.rs` to find the image and
calls the selected adapter to recreate the container. `process.rs` handles
shared command output capture. The adapters handle their manifest rules in
`distrobox_manifest.rs` and `toolbx_manifest.rs`. The Toolbx adapter uses the
MIT/Apache-2.0 `toml` crate to parse standard Toolbx configuration. Cargo pins
the parser and its dependencies in `Cargo.lock`.

```mermaid
flowchart TD
    user["Terminal in the project directory"] --> cli

    subgraph app["Dev Distrobox"]
        cli["cli/controller.rs<br/>Dispatch box commands"]
        project["project.rs<br/>Project path and container name"]
        hardware["hardware/detect.rs<br/>Detect GPU and NPU types"]
        lifecycle["containers::Backend<br/>Select and call the container adapter"]
        preflight["preflight/service.rs<br/>Check engine and device access"]
        snapshots["snapshots/repository.rs<br/>Save, list and verify snapshot images"]
        editor["vscode/editor.rs<br/>Configure and launch the editor"]
        recommendations["vscode/recommendations.rs<br/>Read workspace recommendations"]
        extensions["vscode/extensions.rs<br/>Install container extensions"]
        service["vscode/service.rs<br/>Open project and install extensions"]

        cli --> project
        project --> hardware
        rollback["snapshots/service.rs<br/>Rollback"]
        cli --> rollback
        rollback --> snapshots
        rollback --> lifecycle
        cli --> lifecycle
        cli -->|preflight| preflight
        preflight --> lifecycle
        cli -->|snapshot| snapshots
        cli -->|box code| service
        service --> recommendations
        service --> editor
        service --> extensions
    end

    lifecycle --> distrobox["Distrobox adapter"]
    lifecycle --> toolbx["Toolbx adapter"]
    distrobox --> ini["distrobox.ini"]
    toolbx --> toml["toolbox.conf"]
    distrobox --> podman["Podman"]
    distrobox --> docker["Docker"]
    toolbx --> podman
    snapshots -->|image operations| podman
    snapshots -->|image operations| docker
    podman --> container["Project container"]
    docker --> container
    editor --> vscode["Host VS Code with Dev Containers"]
    vscode -.->|attaches to| container
    extensions -->|code-server| container
```
