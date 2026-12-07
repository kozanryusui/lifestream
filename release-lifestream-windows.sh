#!/usr/bin/env bash
# Builds the Windows release of lifestream with the MinGW toolchain.
# The executable is written to target/x86_64-pc-windows-gnu/release/lifestream.exe.
set -euo pipefail

workspace_root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

"${workspace_root}/release-lifestream.sh" --target x86_64-pc-windows-gnu "$@"
