#!/usr/bin/env bash
# Builds a workspace package in release mode with the host paths remapped out of the binaries.
# Usage: release-build.sh <package> [cargo build arguments...]
set -euo pipefail

if [[ $# -lt 1 ]]; then
    echo "usage: release-build.sh <package> [cargo build arguments...]" >&2
    exit 1
fi
package="$1"
shift

if [[ -n "${RUSTFLAGS:-}" ]]; then
    echo "release-build.sh refuses to build with RUSTFLAGS already set." >&2
    echo "Unset RUSTFLAGS or move required flags into LIFESTREAM_EXTRA_RUSTFLAGS." >&2
    exit 1
fi

if [[ -n "${CARGO_ENCODED_RUSTFLAGS:-}" ]]; then
    echo "release-build.sh refuses to build with CARGO_ENCODED_RUSTFLAGS already set." >&2
    echo "Unset CARGO_ENCODED_RUSTFLAGS or move required flags into LIFESTREAM_EXTRA_RUSTFLAGS." >&2
    exit 1
fi

workspace_root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cargo_home="${CARGO_HOME:-${HOME}/.cargo}"
rustup_home="${RUSTUP_HOME:-${HOME}/.rustup}"
separator=$'\x1f'

rustflags=(
    "--remap-path-prefix=${HOME}=/build/user"
    "--remap-path-prefix=${workspace_root}=/src/lifestream"
    "--remap-path-prefix=${cargo_home}=/cargo"
    "--remap-path-prefix=${rustup_home}=/rustup"
)

if [[ -n "${LIFESTREAM_EXTRA_RUSTFLAGS:-}" ]]; then
    read -r -a extra_rustflags <<< "${LIFESTREAM_EXTRA_RUSTFLAGS}"
    rustflags+=("${extra_rustflags[@]}")
fi

encoded_rustflags="$(printf "%s${separator}" "${rustflags[@]}")"
encoded_rustflags="${encoded_rustflags%"${separator}"}"

cd "${workspace_root}"
CARGO_ENCODED_RUSTFLAGS="${encoded_rustflags}" cargo build --release -p "${package}" "$@"
