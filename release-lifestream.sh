#!/usr/bin/env bash
# Builds the release of lifestream without the development tools.
# The executable is written to target/release/lifestream, or below target/<triple>/ with --target.
set -euo pipefail

workspace_root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

"${workspace_root}/release-build.sh" lifestream --no-default-features "$@"
