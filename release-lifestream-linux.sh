#!/usr/bin/env bash
# Builds the Linux release of lifestream in the Steam Runtime 3 ("sniper") SDK
# container, so the executable needs only the older glibc of that runtime and
# runs on SteamOS and on current desktop distributions.
#
# The container uses the Rust toolchain and the crate cache of the host, at
# the same paths, and builds without network access and without a rustc
# wrapper such as sccache, which is linked against the host. The executable is
# written to target/steamrt/release/lifestream; the separate target folder
# keeps build scripts linked against the host glibc out of the container.
#
# Requires docker or podman. LIFESTREAM_CONTAINER selects the program and
# LIFESTREAM_LINUX_IMAGE the SDK image.
set -euo pipefail

workspace_root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cargo_home="${CARGO_HOME:-${HOME}/.cargo}"
rustup_home="${RUSTUP_HOME:-${HOME}/.rustup}"
image="${LIFESTREAM_LINUX_IMAGE:-registry.gitlab.steamos.cloud/steamrt/sniper/sdk:latest}"

container="${LIFESTREAM_CONTAINER:-}"
if [[ -z "${container}" ]]; then
    for candidate in podman docker; do
        if command -v "${candidate}" > /dev/null; then
            container="${candidate}"
            break
        fi
    done
fi
if [[ -z "${container}" ]]; then
    echo "release-lifestream-linux.sh needs docker or podman." >&2
    exit 1
fi

cd "${workspace_root}"
# The container has no network access, so the crates come from the host cache.
cargo fetch --locked --quiet

"${container}" run --rm --network none \
    --user "$(id -u):$(id -g)" \
    --volume "${workspace_root}:${workspace_root}" \
    --volume "${cargo_home}:${cargo_home}" \
    --volume "${rustup_home}:${rustup_home}:ro" \
    --workdir "${workspace_root}" \
    --env HOME="${HOME}" \
    --env CARGO_HOME="${cargo_home}" \
    --env RUSTUP_HOME="${rustup_home}" \
    --env PATH="${cargo_home}/bin:/usr/local/bin:/usr/bin:/bin" \
    --env CARGO_TARGET_DIR="${workspace_root}/target/steamrt" \
    --env CARGO_NET_OFFLINE=true \
    --env RUSTC_WRAPPER= \
    "${image}" \
    ./release-lifestream.sh --locked "$@"
