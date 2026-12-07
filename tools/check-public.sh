#!/usr/bin/env bash
# Checks that the index of the public repository holds no personal data and
# no private notes.
#
# The pre-commit hook in tools/hooks runs this script. It checks
# the staged content of every tracked file, the root entries against the
# allowlist in .gitignore, and the configured commit email.
#
# Additional patterns, one extended regular expression per line, come from
# .private/public-check-patterns.txt when that file exists. Keep personal
# names, host names and addresses there, never in this script.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

failed=0
self=tools/check-public.sh

patterns=(
    '/home/[A-Za-z0-9_.-]+/'
    '/Users/[A-Za-z0-9_.-]+/'
    '[A-Za-z]:\\+Users\\+'
    '\.private/'
    'reversing/'
    'KNOWN_ISSUES'
    '[A-Z0-9_]+_PLAN\.md'
    'lean-ctx'
)
if [[ -f .private/public-check-patterns.txt ]]; then
    while IFS= read -r line; do
        [[ -n "$line" && "$line" != \#* ]] && patterns+=("$line")
    done < .private/public-check-patterns.txt
fi

for pattern in "${patterns[@]}"; do
    if git grep --cached -I -n -i -E -e "$pattern" -- . ":!$self"; then
        echo "check-public: the lines above match a private pattern" >&2
        failed=1
    fi
done

# E-mail addresses other than the GitHub noreply addresses.
if git grep --cached -I -n -o -E '[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}' -- . ":!$self" \
    | grep -v -E '@(users\.)?noreply\.github\.com$'; then
    echo "check-public: the lines above hold an e-mail address" >&2
    failed=1
fi

# Root entries outside the allowlist of .gitignore.
allowed="$(sed -n 's|^!/\([^/]*\)/\{0,1\}$|\1|p' .gitignore)"
while IFS= read -r entry; do
    if ! grep -qxF "$entry" <<<"$allowed"; then
        echo "check-public: root entry '$entry' is not in the .gitignore allowlist" >&2
        failed=1
    fi
done < <(git ls-files --cached | cut -d/ -f1 | sort -u)

# Commits must not carry a private e-mail address.
email="$(git config user.email || true)"
if [[ -n "$email" && ! "$email" =~ @users\.noreply\.github\.com$ ]]; then
    echo "check-public: user.email '$email' is not a GitHub noreply address" >&2
    failed=1
fi

exit "$failed"
