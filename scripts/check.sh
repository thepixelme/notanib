#!/bin/bash
# Every check there is, on this computer. It never pushes. When everything passed and
# all of it is committed, it notes which commit that was, for scripts/push.sh.
#
#   scripts/check.sh           everything that needs nothing of yours
#   scripts/check.sh --trash   also puts a test file in your Trash or Recycle Bin and takes it out
#   scripts/check.sh --github  what GitHub's computers can judge: .github/workflows/checks.yml
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
case ${1:-} in
    "" | --trash | --github) mode=${1:-} ;;
    *) echo "There is no $1. Try --trash, or nothing." >&2 && exit 2 ;;
esac
export PATH="$HOME/.cargo/bin:$PATH"

failed=() skipped=()
log=$(mktemp)
passed="$(git rev-parse --absolute-git-dir)/notanib-checked"
commit=$(git rev-parse HEAD)
rm -f "$passed"

check() {
    local name=$1 from=$SECONDS
    shift
    printf '%-44s' "$name"
    if "$@" >"$log" 2>&1 </dev/null; then
        echo "passed  $((SECONDS - from)) s"
    else
        echo "FAILED"
        tail -n 60 "$log"
        failed+=("$name")
    fi
}

skip() {
    printf '%-44s%s\n' "$1" "SKIPPED: $2"
    skipped+=("$1")
}

trash="trash::tests::goes_to_the_trash_and_comes_back"

check "Formatting" cargo fmt --all --check
check "Code" cargo clippy --locked --all-targets --all-features -- -D warnings
# The ignored tests fill a small disk image and eject it, so they need macOS.
if [ "$(uname)" = Darwin ]; then
    check "Tests" cargo test --locked -- --include-ignored --skip "$trash"
else
    check "Tests" cargo test --locked
    skip "Tests with a full disk" "they need macOS"
fi
if [ "$mode" = --trash ]; then
    check "The Trash" cargo test --locked -p notanib-core -- --include-ignored "$trash"
else
    skip "The Trash" "it uses your real one. Add --trash to run it"
fi
check "The app builds" cargo build --locked
if [ "$mode" = --github ]; then
    skip "Speed limits" "GitHub's computers vary too much"
else
    check "Speed limits" cargo test --locked --release -p notanib-core --test speed -- --nocapture
fi
if [ "$mode" = --github ]; then
    skip "Known flaws, licences and sources" "licences and sources have a job of their own"
elif command -v cargo-deny >/dev/null; then
    check "Known flaws, licences and sources" cargo deny --locked check
else
    skip "Known flaws, licences and sources" "cargo-deny isn't installed"
fi

rm -f "$log"
echo
[ ${#skipped[@]} -eq 0 ] || echo "Not checked: $(printf '%s; ' "${skipped[@]}" | sed 's/; $//')."
if [ ${#failed[@]} -gt 0 ]; then
    echo "FAILED: $(printf '%s; ' "${failed[@]}" | sed 's/; $//')."
    exit 1
fi
if [ ${#skipped[@]} -gt 0 ]; then
    echo "Everything passed that was checked, in $SECONDS s."
else
    echo "Everything passed, in $SECONDS s."
fi
if [ "$mode" = --github ]; then
    exit
fi
if [ -n "$(git status --porcelain)" ] || [ "$(git rev-parse HEAD)" != "$commit" ]; then
    echo "Not all of it is committed, so this counts for no commit."
else
    echo "$commit" >"$passed"
    echo "Checked: $commit"
fi
