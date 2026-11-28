#!/bin/sh
# Pushes HEAD to both remotes:
#   - Gitea gets HEAD as is.
#   - GitHub gets a commit with the same message and tree, minus the private
#     project notes (PRIVATE below). It sits on top of GitHub's current main,
#     so GitHub's history only moves forward (no force push).
# Credentials come from the KDE Wallet (git-credential-libsecret).
set -eu

GITEA=https://gitea.natsuchan.net/alexys/Natsupak.git
GITHUB=https://github.com/AstralOreo/natsupak.git
PRIVATE="CLAUDE.md memory.md restart.md backlog.md"

cd "$(git rev-parse --show-toplevel)"
export GIT_TERMINAL_PROMPT=0

git push -q "$GITEA" HEAD:main
echo "Gitea:  $(git ls-remote "$GITEA" refs/heads/main | cut -c1-7)"

# HEAD's tree without the private files.
idx="$(git rev-parse --git-dir)/github-mirror-index"
trap 'rm -f "$idx"' EXIT
GIT_INDEX_FILE="$idx" git read-tree HEAD
GIT_INDEX_FILE="$idx" git rm -q --cached --ignore-unmatch $PRIVATE
tree=$(GIT_INDEX_FILE="$idx" git write-tree)

parent=$(git ls-remote "$GITHUB" refs/heads/main | cut -f1)
if [ -n "$parent" ]; then
    git fetch -q "$GITHUB" main
    if [ "$(git rev-parse "$parent^{tree}")" = "$tree" ]; then
        echo "GitHub: ${parent%"${parent#???????}"} (already up to date)"
        exit 0
    fi
fi

# Same author, committer and dates as HEAD.
GIT_AUTHOR_NAME=$(git log -1 --format=%an HEAD)
GIT_AUTHOR_EMAIL=$(git log -1 --format=%ae HEAD)
GIT_AUTHOR_DATE=$(git log -1 --format=%aI HEAD)
GIT_COMMITTER_NAME=$(git log -1 --format=%cn HEAD)
GIT_COMMITTER_EMAIL=$(git log -1 --format=%ce HEAD)
GIT_COMMITTER_DATE=$(git log -1 --format=%cI HEAD)
export GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_AUTHOR_DATE GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_COMMITTER_DATE

if [ -n "$parent" ]; then
    commit=$(git log -1 --format=%B HEAD | git commit-tree "$tree" -p "$parent")
else
    commit=$(git log -1 --format=%B HEAD | git commit-tree "$tree")
fi
git push -q "$GITHUB" "$commit:refs/heads/main"
echo "GitHub: $(git ls-remote "$GITHUB" refs/heads/main | cut -c1-7) (without $PRIVATE)"
