#!/bin/bash
# For GitHub's checks: is there code in this change, or only text? Anything it can't
# tell counts as code. EVENT and BEFORE come from .github/workflows/checks.yml.
set -euo pipefail
cd "$(dirname "$0")/.."

none=0000000000000000000000000000000000000000
case ${EVENT:-} in
    pull_request) from=HEAD^1 ;; # GitHub checks out the change merged into main
    push) from=${BEFORE:-$none} ;;
    *) from=$none ;;
esac

code=false
if [ "$from" = "$none" ] || ! git cat-file -e "$from^{commit}" 2>/dev/null; then
    code=true
else
    # Conflict marks are looked for in text too. Two spaces at the end of a line are Markdown.
    git -c core.whitespace=-trailing-space,-space-before-tab diff --check "$from" HEAD
    checks=()
    while IFS= read -r -d '' file; do
        case $file in
            .github/workflows/* | scripts/* | deny.toml | .gitattributes) checks+=("$file") code=true ;;
            crates/* | samples/*) code=true ;;
            docs/* | assets/*.md | *.md | LICENSE | .github/*) ;;
            *) code=true ;;
        esac
    done < <(git diff --name-only --no-renames -z "$from" HEAD)
    if [ ${#checks[@]} -gt 0 ]; then
        echo "::warning title=This changes the checks themselves::${checks[*]}. Read these files before merging."
    fi
fi
echo "Code: $code"
echo "code=$code" >>"${GITHUB_OUTPUT:-/dev/null}"
