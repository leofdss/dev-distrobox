#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

if (( $# == 0 )); then
    set -- x86_64 aarch64 riscv64
fi

mkdir -p dist
for arch in "$@"; do
    case "$arch" in
        x86_64 | aarch64) target="$arch-unknown-linux-gnu" ;;
        riscv64) target="riscv64gc-unknown-linux-gnu" ;;
        *)
            printf 'Unsupported architecture: %s\n' "$arch" >&2
            exit 1
            ;;
    esac

    linker=cc
    if [[ "$arch" != "$(uname -m)" ]]; then
        linker="$arch-linux-gnu-gcc"
    fi

    cargo rustc --offline --locked --release --target "$target" \
        --target-dir target --bin devdistrobox -- \
        -C "linker=$linker" -C target-feature=+crt-static
    install -m 755 "target/$target/release/devdistrobox" "dist/devdistrobox-linux-$arch"
done
