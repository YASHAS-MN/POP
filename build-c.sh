#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
: "${CC:=gcc}"
mkdir -p build
"$CC" -std=c17 -O2 -fstack-protector-strong -D_FORTIFY_SOURCE=2 -Wall -Wextra -Wpedantic \
  src/main.c src/metrics.c -lm -o build/pop
printf 'Built %s/build/pop\n' "$PWD"
