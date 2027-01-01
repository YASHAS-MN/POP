#!/usr/bin/env bash
# CI only: package the already-tested executable, without signing keys or state.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
[[ $(uname -s) == Linux && $(uname -m) == x86_64 ]]
sha=$(git rev-parse HEAD)
[[ -x backend/target/release/pop ]]
out=build/ci-artifact
mkdir -p "$out"
install -m 755 backend/target/release/pop "$out/pop"
printf '%s\n' "$sha" > "$out/commit"
getconf GNU_LIBC_VERSION > "$out/glibc"
(cd "$out" && sha256sum pop > SHA256SUMS)
