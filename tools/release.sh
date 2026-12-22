#!/usr/bin/env bash
# Builds a release and publishes it as a draft on GitHub.
#
# Usage: tools/release.sh <version> [--notes <file>] [--no-changes] [--yes]
#
# The version is the workspace version in Cargo.toml; the apworld takes it as
# its world version. The script:
#   1. checks the tree: clean, based on origin/main, tag not taken, gh logged in;
#   2. sets the version and commits "Release <version>" when it changes;
#   3. checks that the committed definition JSON and stream API files are current;
#   4. builds the Windows executable and scans it for host paths and names;
#   5. builds the Linux executable in the Steam Runtime SDK container, scans
#      it and checks that it needs no glibc newer than LINUX_GLIBC;
#   6. builds the apworld;
#   7. packs the executables, the apworld and the stream API files into
#      target/dist with LICENSE;
#   8. after confirmation, pushes the commit and the tag to main and creates
#      a draft release with the four packages. Publish the draft on GitHub.
#
# --notes puts the text of a file above the generated change list.
# --no-changes leaves the change list out of the release notes.
# --yes skips the confirmation. LIFESTREAM_LEAK_PATTERNS adds space-separated
# strings to the executable scan; LIFESTREAM_REPO overrides the owner/name
# that the script reads from the origin URL.
set -euo pipefail

usage() {
    echo "usage: tools/release.sh <version> [--notes <file>] [--no-changes] [--yes]" >&2
    exit 1
}

version=""
notes_file=""
confirmed=false
changes=true
while [[ $# -gt 0 ]]; do
    case "$1" in
        --notes)
            [[ $# -ge 2 ]] || usage
            notes_file="$2"
            shift 2
            ;;
        --no-changes)
            changes=false
            shift
            ;;
        --yes)
            confirmed=true
            shift
            ;;
        -*) usage ;;
        *)
            [[ -z "${version}" ]] || usage
            version="$1"
            shift
            ;;
    esac
done
[[ "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || usage
if [[ -n "${notes_file}" ]]; then
    notes_file="$(realpath "${notes_file}")"
    [[ -f "${notes_file}" ]] || { echo "notes file ${notes_file} is missing" >&2; exit 1; }
fi

# Newest glibc symbol version that the Linux executable may need.
LINUX_GLIBC=2.31

workspace_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${workspace_root}"

fail() {
    echo "release: $*" >&2
    exit 1
}

step() {
    echo "==> $*"
}

# 1. Checks
step "Checks"
command -v gh > /dev/null || fail "gh is not installed"
command -v objdump > /dev/null || fail "objdump is not installed"
command -v docker > /dev/null || command -v podman > /dev/null || fail "docker or podman is not installed"
gh auth status > /dev/null 2>&1 || fail "gh is not logged in; run gh auth login"
repo="${LIFESTREAM_REPO:-$(git remote get-url origin | sed -E 's#\.git$##; s#.*[:/]([^/:]+/[^/:]+)$#\1#')}"
[[ "${repo}" =~ ^[^/]+/[^/]+$ ]] || fail "cannot read the repository from the origin URL; set LIFESTREAM_REPO"
[[ -z "$(git status --porcelain)" ]] || fail "the working tree has changes"
git fetch --quiet --tags origin
git merge-base --is-ancestor origin/main HEAD || fail "HEAD does not contain origin/main"
! git rev-parse --quiet --verify "refs/tags/${version}" > /dev/null || fail "tag ${version} exists"
[[ -z "$(git ls-remote --tags origin "refs/tags/${version}")" ]] || fail "tag ${version} exists on origin"
previous_tag="$(git describe --tags --abbrev=0 2> /dev/null || true)"

# 2. Version
step "Version ${version}"
sed -i -E "/^\[workspace\.package\]/,/^\[/ s/^version = \"[^\"]*\"/version = \"${version}\"/" Cargo.toml
grep -q "^version = \"${version}\"" Cargo.toml || fail "cannot set the version in Cargo.toml"
cargo update --workspace --quiet
if [[ -n "$(git status --porcelain)" ]]; then
    git add Cargo.toml Cargo.lock
    git commit --quiet -m "Release ${version}"
fi
commit="$(git rev-parse HEAD)"

# 3. Definition and stream API files
step "Definition JSON and stream API files"
cargo run --quiet -p tools -- api export --check
cargo run --quiet -p tools -- randomizer build
[[ -z "$(git status --porcelain)" ]] ||
    fail "randomizer build changed files; review and commit them, then run the script again"

patterns=("${HOME}" "${USER:-$(id -un)}" "$(hostname)")
if [[ -n "${LIFESTREAM_LEAK_PATTERNS:-}" ]]; then
    read -r -a extra_patterns <<< "${LIFESTREAM_LEAK_PATTERNS}"
    patterns+=("${extra_patterns[@]}")
fi

# Fails when an executable contains a host path or name.
scan() {
    local pattern
    for pattern in "${patterns[@]}"; do
        [[ -n "${pattern}" ]] || continue
        if grep -a -q -F -- "${pattern}" "$1"; then
            fail "$1 contains \"${pattern}\""
        fi
    done
}

# 4. Windows executable
step "Windows executable"
./release-lifestream-windows.sh
exe="target/x86_64-pc-windows-gnu/release/lifestream.exe"
scan "${exe}"

# 5. Linux executable
step "Linux executable"
./release-lifestream-linux.sh
linux_exe="target/steamrt/release/lifestream"
scan "${linux_exe}"
# The Steam Runtime 3 SDK provides glibc 2.31. A newer symbol version means
# that the build did not use the container.
glibc="$(objdump -T "${linux_exe}" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -n 1)"
[[ -n "${glibc}" ]] || fail "cannot read the glibc symbol versions of ${linux_exe}"
[[ "$(printf '%s\n%s\n' "${glibc}" "${LINUX_GLIBC}" | sort -V | tail -n 1)" == "${LINUX_GLIBC}" ]] ||
    fail "${linux_exe} needs glibc ${glibc}, newer than ${LINUX_GLIBC}"
echo "${linux_exe} needs glibc ${glibc}"

# 6. Apworld
step "Apworld"
cargo run --quiet -p tools -- randomizer apworld

# 7. Packages
step "Packages"
dist="target/dist"
mkdir -p "${dist}"
windows_zip="${dist}/lifestream-${version}-windows-x86_64.zip"
apworld_zip="${dist}/lifestream-${version}-archipelago-apworld.zip"
linux_tar="${dist}/lifestream-${version}-linux-x86_64.tar.gz"
api_zip="${dist}/lifestream-${version}-stream-api.zip"
rm -f "${windows_zip}" "${linux_tar}" "${apworld_zip}" "${api_zip}"
zip -q -j "${windows_zip}" "${exe}" LICENSE
# The archive keeps the executable bit and names no host user.
tar -czf "${linux_tar}" --owner=0 --group=0 --numeric-owner \
    -C "$(dirname "${linux_exe}")" lifestream -C "${workspace_root}" LICENSE
zip -q -j "${apworld_zip}" randomizer/generated/lifestream.apworld LICENSE
zip -q -j "${api_zip}" api/schema.json api/asyncapi.json api/example/overlay.html doc/stream-api.md LICENSE
sha256sum "${windows_zip}" "${linux_tar}" "${apworld_zip}" "${api_zip}"

# 8. Publication
notes="$(mktemp)"
trap 'rm -f "${notes}"' EXIT
{
    if [[ -n "${notes_file}" ]]; then
        cat "${notes_file}"
        echo
    fi
    echo "For Archipelago games, use \`$(basename "${apworld_zip}")\` from this release."
    if [[ "${changes}" == true && -n "${previous_tag}" ]]; then
        echo
        echo "## Changes since ${previous_tag}"
        echo
        git log --reverse --format='- %s' "${previous_tag}..${commit}" | grep -v '^- Release ' || true
    fi
} > "${notes}"
echo
cat "${notes}"
echo
if [[ "${confirmed}" != true ]]; then
    read -r -p "Push ${commit:0:9} and tag ${version} to ${repo} and create the draft release? [y/N] " answer
    [[ "${answer}" == y || "${answer}" == Y ]] || fail "stopped before the push; the zips stay in ${dist}"
fi
step "Push and draft release"
git tag "${version}" "${commit}"
git push --quiet origin "${commit}:refs/heads/main" "refs/tags/${version}"
gh release create "${version}" --repo "${repo}" --draft --verify-tag \
    --title "${version}" --notes-file "${notes}" \
    "${windows_zip}" "${linux_tar}" "${apworld_zip}" "${api_zip}"
