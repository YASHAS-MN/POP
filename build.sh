#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
if [[ ${1:-} == --ci ]]; then
    shift
    exec bash scripts/fetch-build.sh "$@"
fi
[[ $# == 0 ]] || { echo "Usage: bash build.sh [--ci [--from-dir DIR]]" >&2; exit 1; }
command -v cargo >/dev/null || { echo "Install rustc and cargo first." >&2; exit 1; }
if [[ ! -f backend/Cargo.lock ]]; then cargo generate-lockfile --manifest-path backend/Cargo.toml; fi
cargo build --manifest-path backend/Cargo.toml --release --locked
printf 'Built %s/backend/target/release/pop\n' "$PWD"
