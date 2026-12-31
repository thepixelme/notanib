#!/bin/bash
# For GitHub's checks: is there code in this change, or only text? Anything it can't
# tell counts as code. EVENT comes from .github/workflows/checks.yml.
set -euo pipefail
cd "$(dirname "$0")/.."

code=false
if [ "${EVENT:-}" != pull_request ]; then
    code=true
else
    from=HEAD^1 # GitHub checks out the change merged into main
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
