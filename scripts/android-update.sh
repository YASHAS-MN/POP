#!/usr/bin/env bash
# Stage only the exact-checkout owner-signed CI artifact for authenticated LAN delivery.
set -euo pipefail
umask 077
cd "$(dirname "$(readlink -f "$0")")/.."
repo=YASHAS-MN/POP
sha=$(git rev-parse HEAD)
git diff --quiet HEAD -- || { echo 'Use a clean checkout.' >&2; exit 1; }
mapfile -t config < "$HOME/.local/share/pop-v021/config"
[[ ${#config[@]} == 3 && ${config[2]} == /* ]] || exit 1
state=${config[2]}
[[ -d $state && -O $state && ! -L $state ]] || exit 1
tmp=$(mktemp -d)
stage=
trap 'rm -rf -- "$tmp"; [[ -z $stage ]] || rm -f -- "$stage"' EXIT
# Explicit run ID supports a re-run or manually dispatched workflow.
run=${1:-}
if [[ -z $run ]]; then
    run=$(gh run list -R "$repo" --workflow android.yml --commit "$sha" --status success --limit 1 --json databaseId --jq '.[0].databaseId // empty')
fi
[[ $run =~ ^[0-9]+$ ]] || { echo 'No successful Android CI run yet.' >&2; exit 1; }
gh run download "$run" -R "$repo" --name "POP-Android-rolling-$sha" --dir "$tmp"
for f in POP.apk commit SHA256SUMS apk-info.txt; do
    [[ -f "$tmp/$f" && ! -L "$tmp/$f" ]] || exit 1
done
[[ $(<"$tmp/commit") == "$sha" ]] || exit 1
grep -q "^package: name='io.github.yashasmn.pop' " "$tmp/apk-info.txt"
! grep -q application-debuggable "$tmp/apk-info.txt"
manifest=$(<"$tmp/SHA256SUMS")
[[ $manifest =~ ^([a-f0-9]{64})[[:space:]][[:space:]]POP.apk$ ]] || exit 1
expected=${BASH_REMATCH[1]}
[[ $(wc -c < "$tmp/POP.apk") -le 2097152 ]] || exit 1
actual=$(sha256sum "$tmp/POP.apk"); [[ ${actual%% *} == "$expected" ]] || exit 1
stage=$(mktemp "$state/.android-update.XXXXXX")
install -m 600 "$tmp/POP.apk" "$stage"
mv -fT "$stage" "$state/android-update.apk"
stage=
echo 'Verified rolling APK staged. On Android, press Back > Check for updates.'
