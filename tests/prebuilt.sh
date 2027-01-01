#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)
temp=$(mktemp -d); trap 'rm -rf -- "$temp"' EXIT
mkdir -p "$temp/repo/scripts" "$temp/artifact"
cp "$root/scripts/fetch-build.sh" "$temp/repo/scripts/"
cd "$temp/repo"
git init -q
git -c user.name=Test -c user.email=test@example.invalid add scripts
git -c user.name=Test -c user.email=test@example.invalid commit -qm test
git rev-parse HEAD > "$temp/artifact/commit"
getconf GNU_LIBC_VERSION > "$temp/artifact/glibc"
cp /bin/true "$temp/artifact/pop"
(cd "$temp/artifact" && sha256sum pop > SHA256SUMS)
bash scripts/fetch-build.sh --from-dir "$temp/artifact"
cmp backend/target/release/pop /bin/true
printf 'corrupt' >> "$temp/artifact/pop"
if bash scripts/fetch-build.sh --from-dir "$temp/artifact"; then exit 1; fi
cmp backend/target/release/pop /bin/true
cp /bin/true "$temp/artifact/pop"
printf 'wrong commit\n' > "$temp/artifact/commit"
if bash scripts/fetch-build.sh --from-dir "$temp/artifact"; then exit 1; fi
cmp backend/target/release/pop /bin/true
git rev-parse HEAD > "$temp/artifact/commit"
printf 'glibc 999.0\n' > "$temp/artifact/glibc"
if bash scripts/fetch-build.sh --from-dir "$temp/artifact"; then exit 1; fi
getconf GNU_LIBC_VERSION > "$temp/artifact/glibc"
printf '\n# dirty\n' >> scripts/fetch-build.sh
if bash scripts/fetch-build.sh --from-dir "$temp/artifact"; then exit 1; fi
cmp backend/target/release/pop /bin/true
echo 'PASS: matching artifact accepted; corruption, wrong commit, incompatible glibc and dirty checkout rejected.'
