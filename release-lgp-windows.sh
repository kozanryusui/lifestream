#!/usr/bin/env bash
# Builds the Windows release of the lgp archive program with the MinGW toolchain.
# The executable is written to target/x86_64-pc-windows-gnu/release/lgp.exe.
set -euo pipefail

workspace_root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

"${workspace_root}/release-build.sh" lgp --target x86_64-pc-windows-gnu "$@"
