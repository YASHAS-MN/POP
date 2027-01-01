#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$(dirname "$(readlink -f "$0")")/.."
mapfile -t settings < config
[[ ${#settings[@]} == 3 ]] || exit 1
iface=${settings[0]} host=${settings[1]}
export POP_STATE_DIR=${settings[2]}
# No network is also a valid startup state: hostname-only TLS, listener waits.
ip=$(ip -4 -o addr show dev "$iface" scope global 2>/dev/null | awk 'NR==1 {split($4,a,"/");print a[1]}' || true)
bash scripts/tls.sh "${ip:--}" "$host"
exec ./pop --bind "${ip:-0.0.0.0}" --hostname "$host" --lan-interface "$iface" --managed --web ./web --state-dir "$POP_STATE_DIR"
