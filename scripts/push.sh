#!/bin/bash
# Sends a branch to GitHub, for a pull request. Never main: that takes only pull requests.
# It sends one commit, named in full, and only when the checks have passed for it. It
# never forces.
#
#   scripts/push.sh <all 40 characters of that commit>
#
# Before the first push, tell git what must never be in anything that is sent, such as
# an address of your own. That stays on this computer:
#
#   git config --add notanib.private you@example.com
set -euo pipefail
cd "$(dirname "$0")/.."

no() {
    echo "Not pushed: $1." >&2
    exit 1
}

commit=${1:-}
[[ $# -eq 1 && $commit =~ ^[0-9a-f]{40}$ ]] || no "say which commit, in full"
branch=$(git symbolic-ref --quiet --short HEAD) || no "this isn't a branch"
case $branch in main | old/*) no "$branch never goes to GitHub. Make a branch for a pull request" ;; esac
[ "$(git rev-parse HEAD)" = "$commit" ] || no "$branch isn't at that commit"
[ -z "$(git status --porcelain)" ] || no "not everything is committed"

# Versions from before notanib was made public are kept as old/..., and stay here.
while IFS= read -r old; do
    if git merge-base "$commit" "$old" >/dev/null; then
        no "it holds versions from ${old#refs/heads/}, which stay on this computer"
    fi
done < <(git for-each-ref --format='%(refname)' refs/heads/old/)

url=$(git config remote.origin.url)
main=$(git ls-remote "$url" refs/heads/main | cut -f1) || no "GitHub can't be reached"
there=$(git ls-remote "$url" "refs/heads/$branch" | cut -f1) || no "GitHub can't be reached"
new=("$commit")
if [ -n "$main" ]; then
    git cat-file -e "$main^{commit}" 2>/dev/null || no "GitHub's main isn't here yet. Fetch it first"
    new+=("^$main")
fi
[ "$there" != "$commit" ] || no "GitHub has that commit already"
if [ -n "$there" ]; then
    git merge-base --is-ancestor "$there" "$commit" 2>/dev/null || no "GitHub has something that isn't here"
    new+=("^$there")
fi

# Everything that would be sent: who wrote it, the messages, the names and what is in the files.
private=$(git config --get-all notanib.private) || no "git doesn't know what is private. See the top of this file"
emails=$(git log --format='%ae%n%ce' "${new[@]}") || no "its commits can't be read"
! grep -vq '@users\.noreply\.github\.com$' <<<"$emails" || no "a commit has an address that isn't GitHub's private one"
sent=$(mktemp)
trap 'rm -f "$sent"' EXIT
git log -m -p --text --no-ext-diff --no-textconv --format='%an%n%cn%n%B' "${new[@]}" >"$sent" || no "its files can't be read"
found=$(LC_ALL=C grep -aciF -e "$private" "$sent") || [ "$found" = 0 ] || no "it couldn't be searched"
[ "$found" = 0 ] || no "something private is in it, on $found lines"

# A private project pays for every run, so there runs have to be off.
if [[ $url =~ github\.com[:/](.+)$ ]]; then
    project=repos/${BASH_REMATCH[1]%.git}
    private_there=$(gh api "$project" --jq .private 2>/dev/null) || no "GitHub doesn't say whether notanib is private"
    if [ "$private_there" != false ]; then
        runs=$(gh api "$project/actions/permissions" --jq .enabled 2>/dev/null) || true
        [ "$runs" = false ] || no "notanib is private, and runs on GitHub aren't off"
    fi
fi

checked="$(git rev-parse --absolute-git-dir)/notanib-checked"
if [ "$(cat "$checked" 2>/dev/null)" != "$commit" ]; then
    scripts/check.sh || no "the checks didn't pass"
    [ "$(cat "$checked" 2>/dev/null)" = "$commit" ] || no "the checks don't count for this commit"
fi

# Git may be told to refuse a plain push. The longest address wins, so this one goes through.
git -c "url.$url.pushInsteadOf=$url" push "$url" "$commit:refs/heads/$branch"
[ "$(git ls-remote "$url" "refs/heads/$branch" | cut -f1)" = "$commit" ] || no "GitHub's $branch isn't what was sent"
echo "Pushed $branch: $commit"
