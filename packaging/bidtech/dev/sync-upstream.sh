#!/usr/bin/env bash
# Bring storytold/figcraft's main into this fork's branch:
#
#   packaging/bidtech/dev/sync-upstream.sh [commit]
#
# With a commit (one on upstream/main), merges only up to it: a large sync can go in steps.
#
# Adds the `upstream` remote when it is missing, fetches, and merges upstream/main with a merge
# commit (nothing is rebased, nothing is pushed). The fork runs only its own workflows (KEEP below):
# upstream's need storytold's secrets or run on every operating system at every push, which a
# private fork pays for. A workflow upstream changed or added is taken out again, whether the merge
# went through or stopped on it. Any other conflict stops the script for a person to resolve
# (then `git commit` finishes the merge).
set -euo pipefail

KEEP=(deploy-bidtech.yml actions.lock)
UPSTREAM_URL=https://github.com/storytold/figcraft.git

cd "$(git rev-parse --show-toplevel)"
git remote get-url upstream >/dev/null 2>&1 || git remote add upstream "$UPSTREAM_URL"
if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
  echo "error: commit or stash your changes first" >&2
  exit 1
fi
git fetch -q upstream main
target="${1:-upstream/main}"
if ! git merge-base --is-ancestor "$target" upstream/main 2>/dev/null; then
  echo "error: $target is not a commit on upstream/main" >&2
  exit 1
fi
behind="$(git rev-list --count "HEAD..$target")"
if (( behind == 0 )); then
  echo "up to date with upstream"
  exit 0
fi
echo "merging $behind upstream commit(s)"
merged=1
git merge --no-ff --no-edit "$target" || merged=0

# Every workflow in the tree or in conflict that isn't one of the fork's own.
drop=()
while IFS= read -r f; do
  [[ -n "$f" ]] || continue
  name="${f#.github/workflows/}"
  keep=0
  for k in "${KEEP[@]}"; do
    [[ "$name" == "$k" ]] && keep=1
  done
  (( keep )) || drop+=("$f")
done < <({ git ls-files -- .github/workflows; git diff --name-only --diff-filter=U -- .github/workflows; } | sort -u)
if (( ${#drop[@]} )); then
  echo "taking upstream's workflows out again: ${drop[*]}"
  # -f: a workflow upstream added is already staged when the merge stopped.
  git rm -q -f --ignore-unmatch -- "${drop[@]}"
fi

if (( merged )); then
  if (( ${#drop[@]} )); then
    git commit -q -m "bidtech: keep upstream's workflows out after the merge"
  fi
  echo "merged"
  exit 0
fi
left="$(git diff --name-only --diff-filter=U)"
if [[ -n "$left" ]]; then
  echo "error: resolve these conflicts, then run git commit:" >&2
  echo "$left" >&2
  exit 1
fi
git commit -q --no-edit
echo "merged (conflicts were upstream workflows only)"
