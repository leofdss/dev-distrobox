#!/usr/bin/env bash

# Keep the installer in a function so Bash reads it in full before running it over a pipe.
install_devdistrobox() (
    set -euo pipefail

    if (( $# > 1 )); then
        printf 'Usage: install.sh [path-to-binary]\n' >&2
        exit 2
    fi

    bin_dir="$HOME/.local/bin"
    alias_path="$bin_dir/box"
    mkdir -p -- "$bin_dir"
    own_alias() {
        [[ -L "$alias_path" && "$(readlink -- "$alias_path")" == devdistrobox ]]
    }
    if [[ -e "$alias_path" || -L "$alias_path" ]] && ! own_alias; then
        printf 'Cannot install because %s already exists.\n' "$alias_path" >&2
        exit 1
    fi

    download="$(mktemp "$bin_dir/.devdistrobox.XXXXXXXX")"
    trap 'rm -f -- "$download"' EXIT

    if (( $# == 1 )); then
        cp -- "$1" "$download"
    else
        arch="$(uname -m)"
        if [[ "$(uname -s)" != Linux || ! "$arch" =~ ^(x86_64|aarch64|riscv64)$ ]]; then
            printf 'This installer supports Linux on x86_64, aarch64 and riscv64.\n' >&2
            exit 1
        fi

        curl --fail --silent --show-error --location \
            --output "$download" \
            "https://github.com/leofdss/dev-distrobox/releases/latest/download/devdistrobox-linux-$arch"
    fi

    chmod 755 "$download"
    "$download" --version
    alias_created=false
    if ! own_alias; then
        if ln -sT -- devdistrobox "$alias_path"; then
            alias_created=true
        elif ! own_alias; then
            exit 1
        fi
    fi
    if ! mv -fT -- "$download" "$bin_dir/devdistrobox"; then
        if "$alias_created" && own_alias &&
            [[ ! -f "$bin_dir/devdistrobox" || ! -x "$bin_dir/devdistrobox" ]]; then
            rm -- "$alias_path"
        fi
        exit 1
    fi
)

install_devdistrobox "$@"
