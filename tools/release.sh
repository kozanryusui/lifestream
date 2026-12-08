#!/usr/bin/env bash
# Builds a release and publishes it as a draft on GitHub.
#
# Usage: tools/release.sh <version> [--notes <file>] [--no-changes] [--yes]
#
# The version is the workspace version in Cargo.toml; the apworld takes it as
# its world version. The script:
#   1. checks the tree: clean, based on origin/main, tag not taken, gh logged in;
#   2. sets the version and commits "Release <version>" when it changes;
#   3. checks that the committed definition JSON is current;
#   4. builds the Windows executable and scans it for host paths and names;
#   5. builds the apworld;
#   6. packs both into target/dist with LICENSE;
#   7. after confirmation, pushes the commit and the tag to main and creates
#      a draft release with both zips. Publish the draft on GitHub.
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

# 3. Definition
step "Definition JSON"
cargo run --quiet -p tools -- randomizer build
[[ -z "$(git status --porcelain)" ]] ||
    fail "randomizer build changed files; review and commit them, then run the script again"

# 4. Windows executable
step "Windows executable"
./release-lifestream-windows.sh
exe="target/x86_64-pc-windows-gnu/release/lifestream.exe"
patterns=("${HOME}" "${USER:-$(id -un)}" "$(hostname)")
if [[ -n "${LIFESTREAM_LEAK_PATTERNS:-}" ]]; then
    read -r -a extra_patterns <<< "${LIFESTREAM_LEAK_PATTERNS}"
    patterns+=("${extra_patterns[@]}")
fi
for pattern in "${patterns[@]}"; do
    [[ -n "${pattern}" ]] || continue
    if grep -a -q -F -- "${pattern}" "${exe}"; then
        fail "${exe} contains \"${pattern}\""
    fi
done

# 5. Apworld
step "Apworld"
cargo run --quiet -p tools -- randomizer apworld

# 6. Zips
step "Packages"
dist="target/dist"
mkdir -p "${dist}"
windows_zip="${dist}/lifestream-${version}-windows-x86_64.zip"
apworld_zip="${dist}/lifestream-${version}-archipelago-apworld.zip"
rm -f "${windows_zip}" "${apworld_zip}"
zip -q -j "${windows_zip}" "${exe}" LICENSE
zip -q -j "${apworld_zip}" randomizer/generated/lifestream.apworld LICENSE
sha256sum "${windows_zip}" "${apworld_zip}"

# 7. Publication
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
    --title "${version}" --notes-file "${notes}" "${windows_zip}" "${apworld_zip}"
