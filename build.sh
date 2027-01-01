#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
command -v cargo >/dev/null || { echo "Install rustc and cargo first." >&2; exit 1; }
if [[ ! -f backend/Cargo.lock ]]; then cargo generate-lockfile --manifest-path backend/Cargo.toml; fi
cargo build --manifest-path backend/Cargo.toml --release --locked
printf 'Built %s/backend/target/release/pop\n' "$PWD"
