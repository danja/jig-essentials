#!/usr/bin/env bash
# deploy.sh
# Deploy Jig Essentials to strandz.it/jig-essentials/, following Jiggy's
# docs/deployment.md ("Update Jig Essentials").
#
#   ./deploy.sh              build, test and install on strandz.it
#   ./deploy.sh --pages      also start the Release workflow for GitHub Pages
#
# The Release workflow builds against jig-spec and Jiggy on main, so all three
# checkouts must be committed and pushed. It never commits or pushes.
set -euo pipefail

host=hyperdata

cd "$(dirname "$(realpath "$0")")"

pages=false
for arg in "$@"; do
    case $arg in
        --pages) pages=true ;;
        *) echo "Unknown option $arg" >&2; exit 2 ;;
    esac
done

step() { printf '\n== %s\n' "$*"; }
fail() { echo "deploy: $*" >&2; exit 1; }

check_pushed() {
    local dir=$1
    test "$(git -C "$dir" branch --show-current)" = main || fail "$dir is not on main"
    test -z "$(git -C "$dir" status --porcelain)" || {
        git -C "$dir" status --short
        fail "$dir has uncommitted changes: commit and push them, then rerun"
    }
    git -C "$dir" fetch --quiet origin main
    test "$(git -C "$dir" rev-parse HEAD)" = "$(git -C "$dir" rev-parse origin/main)" ||
        fail "$dir main differs from origin/main: push (or pull) first"
}

step "Check jig-spec, Jiggy and jig-essentials are committed and pushed"
check_pushed ../jig-spec
check_pushed ../jiggy
check_pushed .

step "Build, validate and test"
npm --prefix ../jig-spec ci
npm --prefix ../jiggy ci
npm ci
npm run build
npm run validate
npm test
test -z "$(git status --porcelain)" || {
    git status --short
    fail "the build changed tracked files: commit and push them, then rerun"
}

step "Stage the site"
stage=$(mktemp -d /tmp/jig-essentials.XXXXXXXX)
trap 'rm -rf "$stage"' EXIT
npm run site -- "$stage/jig-essentials"
cp deploy/install-essentials.sh deploy/jig-essentials.conf "$stage/"
release=${stage##*/}

step "Upload and install on $host"
rsync -a "$stage/" "$host:$release/"
ssh -t "$host" "cd './$release' && sudo bash install-essentials.sh"

step "Check the live site"
curl -fsS https://strandz.it/jig-essentials/ | cmp - "$stage/jig-essentials/index.html"
echo "strandz.it/jig-essentials/ matches the local build"

if $pages; then
    step "Start the Release workflow for GitHub Pages"
    gh workflow run release.yml --ref main
    echo "Follow it with: gh run watch"
else
    echo
    echo "GitHub Pages: push a v* tag, or rerun with --pages to dispatch the Release workflow."
fi
