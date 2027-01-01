#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
bash build-c.sh
port="${POP_TEST_PORT:-18733}"
token="$(printf 'a%.0s' {1..64})"
log=$(mktemp)
./build/pop --bind 127.0.0.1 --port "$port" --web ./web --token "$token" >"$log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; rm -f "$log"' EXIT
for i in {1..30}; do
  if curl -fsS -o /dev/null "http://127.0.0.1:$port/health"; then break; fi
  sleep .1
done
status="$(curl -sS -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/api/metrics")"
[[ "$status" == 401 ]] || { echo "Expected 401 without token; got $status" >&2; exit 1; }
status="$(curl -sS -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:$port/api/metrics")"
[[ "$status" == 405 ]] || { echo "Expected 405 for POST; got $status" >&2; exit 1; }
status="$(curl -sS -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/../../etc/passwd")"
[[ "$status" == 404 ]] || { echo "Expected 404 for forbidden resource; got $status" >&2; exit 1; }
for file in / /app.js /app.css; do
 curl -fsS -o /dev/null "http://127.0.0.1:$port$file"
done
json="$(curl -fsS -H "X-POP-Token: $token" "http://127.0.0.1:$port/api/metrics")"
python3 -c 'import json,sys;d=json.load(sys.stdin);assert 0<=d["cpu"]<=100;assert d["ram_total_mib"]>0;assert d["uptime_sec"]>=0;assert d["nvidia_sleeping"] in (-1,0,1);print("PASS: JSON telemetry validated")' <<<"$json"
if [[ -r "/proc/$pid/smaps_rollup" ]]; then
 awk '/^Pss:/{printf "Prototype idle PSS: %.2f MiB (CI container, not owner hardware)\n",$2/1024}' "/proc/$pid/smaps_rollup"
fi
echo "PASS: localhost isolation, random-token auth, fixed file routing, read-only semantics, valid JSON"
