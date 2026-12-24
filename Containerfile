FROM docker.io/library/debian:trixie-slim

ENV RUSTUP_HOME=/opt/rustup

RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        ca-certificates curl gpg \
    && curl -fsSLo /tmp/microsoft.asc https://packages.microsoft.com/keys/microsoft.asc \
    && gpg --batch --dearmor -o /usr/share/keyrings/microsoft.gpg /tmp/microsoft.asc \
    && rm /tmp/microsoft.asc \
    && printf '%s\n' \
        'Types: deb' \
        'URIs: https://packages.microsoft.com/repos/code' \
        'Suites: stable' \
        'Components: main' \
        'Architectures: amd64 arm64' \
        'Signed-By: /usr/share/keyrings/microsoft.gpg' \
        > /etc/apt/sources.list.d/vscode.sources \
    && apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        code podman crun fuse-overlayfs netavark slirp4netns uidmap \
        dbus-user-session locales procps sudo git gcc libc6-dev rustup \
        gcc-aarch64-linux-gnu gcc-riscv64-linux-gnu \
        libc6-dev-arm64-cross libc6-dev-riscv64-cross \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /tmp/rust-setup
COPY rust-toolchain.toml .
RUN rustup show \
    && rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu riscv64gc-unknown-linux-gnu \
    && rustup default "$(rustup show active-toolchain | cut -d ' ' -f 1)"
WORKDIR /

# The CLI validates the engine command printed by Distrobox Assemble.
RUN curl -fsSLo /tmp/distrobox.tar.gz \
        https://codeload.github.com/89luca89/distrobox/tar.gz/refs/tags/1.8.2.5 \
    && echo '0c3bc4785ee3be3b89f93abb7cc0a9f60e56989e81319af140a4b60403b18f80  /tmp/distrobox.tar.gz' | sha256sum -c - \
    && tar -xzf /tmp/distrobox.tar.gz -C /tmp \
    && /tmp/distrobox-1.8.2.5/install --prefix /usr/local \
    && rm -rf /tmp/distrobox.tar.gz /tmp/distrobox-1.8.2.5

RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        libcap2-bin libnss-myhostname \
    && rm -rf /var/lib/apt/lists/* \
    && printf '%%sudo ALL=(ALL:ALL) NOPASSWD: ALL\n' > /etc/sudoers.d/toolbx \
    && chmod 0440 /etc/sudoers.d/toolbx
LABEL com.github.containers.toolbox="true"

COPY dev/setup-podman.sh /usr/local/sbin/setup-dev-podman
COPY dev/podman /usr/local/bin/podman
RUN chmod 755 /usr/local/sbin/setup-dev-podman /usr/local/bin/podman \
    && mkdir -p /etc/containers/containers.conf.d \
    && printf '%s\n' \
        '[containers]' 'cgroups = "disabled"' \
        '[engine]' 'cgroup_manager = "cgroupfs"' \
        '[network]' 'default_rootless_network_cmd = "slirp4netns"' \
        > /etc/containers/containers.conf.d/development.conf

# VS Code's extension host needs the toolchain without shell startup files.
RUN rustup component add rust-src \
    && ln -s "$(rustup which cargo)" /usr/local/bin/cargo \
    && ln -s "$(rustup which rustc)" /usr/local/bin/rustc
