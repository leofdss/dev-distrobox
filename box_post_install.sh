#!/bin/sh
set -eu

if [ ! -f /run/.toolboxenv ]; then
    printf '%s\n' 'Run this setup inside the development Toolbx container.' >&2
    exit 1
fi

cd -- "$(dirname -- "$0")"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

sudo apt-get update
sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    ca-certificates curl gpg

curl -fsSLo "$work/microsoft.asc" https://packages.microsoft.com/keys/microsoft.asc
gpg --batch --no-options --dearmor --output "$work/microsoft.gpg" "$work/microsoft.asc"
sudo install -m 0644 "$work/microsoft.gpg" /usr/share/keyrings/microsoft.gpg
sudo tee /etc/apt/sources.list.d/vscode.sources >/dev/null <<'EOF'
Types: deb
URIs: https://packages.microsoft.com/repos/code
Suites: stable
Components: main
Architectures: amd64 arm64
Signed-By: /usr/share/keyrings/microsoft.gpg
EOF

case "$(dpkg --print-architecture)" in
    amd64) set -- gcc-aarch64-linux-gnu libc6-dev-arm64-cross ;;
    arm64) set -- gcc-x86-64-linux-gnu libc6-dev-amd64-cross ;;
    *)
        printf '%s\n' 'The development setup supports AMD64 and ARM64.' >&2
        exit 1
        ;;
esac

sudo apt-get update
sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    code podman crun fuse-overlayfs netavark slirp4netns uidmap \
    dbus-user-session locales procps git gcc libc6-dev rustup \
    gcc-riscv64-linux-gnu libc6-dev-riscv64-cross "$@"

# The CLI validates the engine command printed by Distrobox Assemble.
curl -fsSLo "$work/distrobox.tar.gz" \
    https://codeload.github.com/89luca89/distrobox/tar.gz/refs/tags/1.8.2.5
printf '%s\n' \
    '0c3bc4785ee3be3b89f93abb7cc0a9f60e56989e81319af140a4b60403b18f80  distrobox.tar.gz' \
    | (cd "$work" && sha256sum -c -)
tar -xzf "$work/distrobox.tar.gz" -C "$work"
sudo "$work/distrobox-1.8.2.5/install" --prefix /usr/local

sudo install -m 0755 dev/setup-podman.sh /usr/local/sbin/setup-dev-podman
sudo install -m 0755 dev/podman /usr/local/bin/podman
sudo install -d /etc/containers/containers.conf.d
sudo tee /etc/containers/containers.conf.d/development.conf >/dev/null <<'EOF'
[containers]
cgroups = "disabled"
[engine]
cgroup_manager = "cgroupfs"
[network]
default_rootless_network_cmd = "slirp4netns"
EOF

# Read the pinned toolchain from rust-toolchain.toml and keep it in the container.
sudo -H env RUSTUP_HOME=/opt/rustup /usr/bin/rustup show
sudo -H env RUSTUP_HOME=/opt/rustup /usr/bin/rustup target add \
    x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu riscv64gc-unknown-linux-gnu
sudo -H env RUSTUP_HOME=/opt/rustup /usr/bin/rustup component add rust-src
# Resolve the tool binaries without using rustup's shared host cache.
for tool in cargo rustc rustdoc cargo-fmt rustfmt cargo-clippy clippy-driver; do
    tool_path=$(sudo -H env RUSTUP_HOME=/opt/rustup /usr/bin/rustup which "$tool")
    sudo ln -sfn "$tool_path" "/usr/local/bin/$tool"
done

/usr/local/bin/cargo fetch --locked
