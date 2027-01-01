#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
ip=${1:?Usage: bash scripts/run.sh LAN_IP [--pair] [--revoke] [--enable-workspace-switch] [--enable-desktop-controls] [--enable-power-controls]}
shift
state=${POP_STATE_DIR:-${XDG_STATE_HOME:-$HOME/.local/state}/pop}
[[ -x backend/target/release/pop ]] || { echo 'Run bash build.sh first.' >&2; exit 1; }
bash scripts/tls.sh "$ip"
exec backend/target/release/pop --bind "$ip" --web ./web --state-dir "$state" "$@"
