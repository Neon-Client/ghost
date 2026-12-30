#!/usr/bin/env bash
set -euo pipefail

usage() {
    cat <<'USAGE'
Build Neon for Windows and Linux and publish it as a GitHub release.

Usage: scripts/release.sh <version> [options]

Options:
  -d, --description <text>  Release description
  -f, --file <path>         Read the description from a Markdown file
  -t, --title <text>        Release title, defaults to the tag
      --replace             Delete the existing release of this version first
      --draft               Create a draft that only maintainers can see
      --dry-run             Build and show the release without publishing it
  -y, --yes                 Publish without asking for confirmation
  -h, --help                Show this help

Without a description, your editor opens with the commits since the last release,
or with the current description when replacing a release.

Examples:
  scripts/release.sh 0.2.0
  scripts/release.sh 0.2.0 -d "Fixes the auto clicker"
  scripts/release.sh 0.2.0 -f notes.md -t "Neon Ghost 0.2.0"
USAGE
}

step() {
    printf '\n\033[1;34m==>\033[0m \033[1m%s\033[0m\n' "$*"
}

fail() {
    printf '\033[1;31merror:\033[0m %s\n' "$*" >&2
    exit 1
}

need_value() {
    [[ $# -ge 2 ]] || fail "$1 needs a value"
}

version=""
description=""
description_file=""
title=""
replace=false
draft=false
dry_run=false
confirmed=false

while [[ $# -gt 0 ]]; do
    case "$1" in
        -d | --description) need_value "$@"; description="$2"; shift 2 ;;
        -f | --file) need_value "$@"; description_file="$(realpath -- "$2")"; shift 2 ;;
        -t | --title) need_value "$@"; title="$2"; shift 2 ;;
        --replace) replace=true; shift ;;
        --draft) draft=true; shift ;;
        --dry-run) dry_run=true; shift ;;
        -y | --yes) confirmed=true; shift ;;
        -h | --help) usage; exit 0 ;;
        -*) fail "unknown option $1, see --help" ;;
        *) [[ -z "$version" ]] || fail "unexpected argument $1"; version="${1#v}"; shift ;;
    esac
done

[[ -n "$version" ]] || { usage; exit 1; }
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "$version is not a version like 0.2.0"
[[ -z "$description" || -z "$description_file" ]] || fail "use either --description or --file"
[[ -z "$description_file" || -r "$description_file" ]] || fail "cannot read $description_file"

cd "$(dirname "$(realpath "${BASH_SOURCE[0]}")")/.."

for tool in cargo cargo-xwin gh git podman; do
    command -v "$tool" >/dev/null || fail "$tool is not installed"
done

tag="v$version"
title="${title:-$tag}"
branch="$(git branch --show-current)"
[[ "$branch" == master ]] || fail "switch to master first, this is ${branch:-a detached commit}"
remote="$(git config "branch.$branch.remote")" || fail "$branch has no upstream"
repository="$(git remote get-url "$remote" | sed -E 's#^.*github\.com[:/]##; s#\.git$##')"

step "Checking $repository"
gh auth status --hostname github.com >/dev/null 2>&1 || fail "log in with: gh auth login"
[[ -z "$(git status --porcelain)" ]] || fail "commit or stash your changes first"
git fetch --quiet --tags --force "$remote"
[[ "$(git rev-parse HEAD)" == "$(git rev-parse "$remote/$branch")" ]] || fail "$branch and $remote/$branch differ, pull or push first"

if $replace; then
    gh release view "$tag" --repo "$repository" >/dev/null 2>&1 || fail "there is no $tag release to replace"
elif [[ -n "$(git ls-remote --tags "$remote" "refs/tags/$tag")" ]]; then
    fail "$tag already exists, use --replace to publish it again"
fi

work="$(mktemp -d)"
restore_version=false
unreleased_head=""

cleanup() {
    if [[ -n "$unreleased_head" ]]; then
        git reset --quiet --soft "$unreleased_head"
    fi

    if $restore_version; then
        git restore --staged --worktree Cargo.toml Cargo.lock
    fi

    rm -rf -- "${work:?}"
}

trap cleanup EXIT
trap 'trap "" INT TERM; kill 0; wait; exit 130' INT TERM

notes="$work/notes.md"

if [[ -n "$description" ]]; then
    printf '%s\n' "$description" >"$notes"
elif [[ -n "$description_file" ]]; then
    cp -- "$description_file" "$notes"
elif $replace; then
    gh release view "$tag" --repo "$repository" --json body --jq .body >"$notes"
    eval "$(git var GIT_EDITOR) \"\$notes\""
else
    previous="$(git describe --tags --abbrev=0 --match 'v*' 2>/dev/null || true)"
    git log --reverse --format='- %s' "${previous:+$previous..}HEAD" >"$notes"
    eval "$(git var GIT_EDITOR) \"\$notes\""
fi

grep -q '[^[:space:]]' "$notes" || fail "the description is empty"

restore_version=true
sed -i -E "/^\[workspace\.package\]/,/^\[/ s/^version = \".*\"/version = \"$version\"/" Cargo.toml
grep -q "^version = \"$version\"$" Cargo.toml || fail "could not set the version in Cargo.toml"
cargo update --quiet --workspace

build_linux() {
    local image=localhost/neon-release:ubuntu-24.04

    podman build --quiet --tag "$image" - <<'CONTAINERFILE'
FROM docker.io/library/ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends gcc g++ libc6-dev make pkg-config ca-certificates
CONTAINERFILE

    podman run --rm --init --security-opt label=disable \
        --volume "$PWD:/source:ro" \
        --volume "$PWD/target/release-linux:/output" \
        --volume "${CARGO_HOME:-$HOME/.cargo}/registry:/cargo/registry:O" \
        --volume "$(rustc --print sysroot):/rust:ro" \
        --env CARGO_HOME=/cargo \
        --env NEON_SKIP_CDYLIB_BUILD=1 \
        --env PATH=/rust/bin:/usr/bin:/bin \
        --workdir /source \
        "$image" \
        cargo build --release --workspace --locked --jobs "$jobs" --target x86_64-unknown-linux-gnu --target-dir /output
}

build_windows() {
    NEON_SKIP_CDYLIB_BUILD=1 cargo xwin build --release --workspace --locked --jobs "$jobs" --target x86_64-pc-windows-msvc --target-dir target
}

step "Building $tag for Linux and Windows"
jobs=$((($(nproc) + 1) / 2))
mkdir -p target/release-linux
build_linux >"$work/linux.log" 2>&1 &
linux=$!
build_windows >"$work/windows.log" 2>&1 &
windows=$!
failed=()
wait "$linux" || failed+=(linux)
wait "$windows" || failed+=(windows)

for platform in "${failed[@]}"; do
    printf '\n%s build:\n' "$platform" >&2
    tail -n 40 "$work/$platform.log" >&2
done

[[ ${#failed[@]} -eq 0 ]] || fail "the build failed for: ${failed[*]}"

assets="$work/assets"
mkdir "$assets"
cp LICENSE \
    target/release-linux/x86_64-unknown-linux-gnu/release/{libneon.so,neon-loader,neon-loader-gui} \
    target/x86_64-pc-windows-msvc/release/{neon.dll,neon-loader.exe,neon-loader-gui.exe} \
    "$assets/"

step "$title ($tag) on $repository"
cat "$notes"
printf '\n'
(cd "$assets" && du -h -- *)

if $dry_run; then
    step "Dry run finished, nothing was published"
    exit 0
fi

if ! $confirmed; then
    printf '\n'
    read -r -p "Publish this release? [y/N] " answer
    [[ "$answer" =~ ^[Yy]$ ]] || fail "cancelled"
fi

if ! git diff --quiet -- Cargo.toml Cargo.lock; then
    unreleased_head="$(git rev-parse HEAD)"
    git commit --quiet --message "release $tag" -- Cargo.toml Cargo.lock
fi

step "Publishing $tag"
git -c credential.helper= -c credential.helper='!gh auth git-credential' push --quiet "$remote" "$branch" || fail "could not push, nothing was published"
unreleased_head=""
restore_version=false

options=(--repo "$repository" --target "$(git rev-parse HEAD)" --title "$title" --notes-file "$notes")

if $draft; then
    options+=(--draft)
fi

if $replace; then
    gh release delete "$tag" --repo "$repository" --cleanup-tag --yes
fi

gh release create "$tag" "$assets"/* "${options[@]}"
git fetch --quiet --tags --force "$remote"
