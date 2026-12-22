FROM docker.io/library/rust:1.96.1-bookworm

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        git gcc-aarch64-linux-gnu gcc-riscv64-linux-gnu \
        libc6-dev-arm64-cross libc6-dev-riscv64-cross \
    && rm -rf /var/lib/apt/lists/* \
    && rustup component add rustfmt clippy \
    && rustup target add aarch64-unknown-linux-gnu riscv64gc-unknown-linux-gnu \
    && groupadd --gid 1000 vscode \
    && useradd --uid 1000 --gid vscode --create-home --shell /bin/bash vscode \
    && chown -R vscode:vscode "$CARGO_HOME" "$RUSTUP_HOME"

USER vscode
