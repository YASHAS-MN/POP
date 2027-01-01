#!/usr/bin/env bash
# Download an artifact for this exact checkout. Never falls back to compilation.
set -euo pipefail
umask 077
cd "$(dirname "$(readlink -f "$0")")/.."
fail() { printf '%s\n' "$*" >&2; exit 1; }
[[ $(uname -s) == Linux && $(uname -m) == x86_64 ]] || fail 'Prebuilt POP is Linux x86_64 only.'
sha=$(git rev-parse HEAD)
git diff --quiet HEAD -- || fail 'Tracked files differ from HEAD. Commit or use a clean worktree.'
tmp=$(mktemp -d)
stage=
trap 'rm -rf -- "$tmp"; if [[ -n $stage ]]; then rm -f -- "$stage"; fi' EXIT
case ${1:-} in
  '')
    [[ $# == 0 ]] || fail 'Usage: fetch-build.sh [--from-dir EXTRACTED_ARTIFACT]'
    command -v gh >/dev/null || fail 'Install gh, then gh auth login; or download the artifact from GitHub Actions and use --from-dir.'
    repo=YASHAS-MN/POP
    run=$(gh run list -R "$repo" --workflow pop.yml --commit "$sha" --event push --status success --limit 1 --json databaseId --jq '.[0].databaseId // empty')
    [[ $run =~ ^[0-9]+$ ]] || fail 'No successful CI build for this commit. Wait for CI; local compilation is not started.'
    gh run download "$run" -R "$repo" --name "pop-linux-x86_64-$sha" --dir "$tmp"
    src=$tmp ;;
  --from-dir)
    [[ $# == 2 && -d $2 ]] || fail 'Supply the extracted artifact directory from the matching trusted GitHub Actions run.'
    src=$(realpath -- "$2") ;;
  *) fail 'Usage: fetch-build.sh [--from-dir EXTRACTED_ARTIFACT]' ;;
esac
# Copy only the four expected files; do not interpret metadata as shell commands.
for f in pop commit glibc SHA256SUMS; do
    [[ -f "$src/$f" && ! -L "$src/$f" ]] || fail "Missing or invalid artifact file: $f"
done
[[ $(<"$src/commit") == "$sha" ]] || fail 'Artifact commit does not match this checkout.'
expected=$(<"$src/SHA256SUMS")
[[ $expected =~ ^([a-f0-9]{64})[[:space:]][[:space:]]pop$ ]] || fail 'Invalid checksum manifest.'
hash=${BASH_REMATCH[1]}
have=$(getconf GNU_LIBC_VERSION)
need=$(<"$src/glibc")
[[ $have =~ ^glibc[[:space:]][0-9]+\.[0-9]+$ && $need =~ ^glibc[[:space:]][0-9]+\.[0-9]+$ ]] || fail 'Unable to verify glibc compatibility.'
[[ $(printf '%s\n%s\n' "${need#glibc }" "${have#glibc }" | sort -V | head -1) == "${need#glibc }" ]] || fail "Build requires $need; installed $have."
mkdir -p backend/target/release
stage=$(mktemp backend/target/release/.pop-ci.XXXXXX)
install -m 755 "$src/pop" "$stage"
actual=$(sha256sum "$stage"); actual=${actual%% *}
[[ $actual == "$hash" ]] || fail 'POP checksum mismatch. Existing binary untouched.'
mv -fT -- "$stage" backend/target/release/pop
stage=
printf 'Verified CI binary for %s installed at backend/target/release/pop\n' "$sha"
echo 'No compilation or running service changes performed.'
