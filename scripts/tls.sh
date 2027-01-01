#!/usr/bin/env bash
# Local CA and IP-bound leaf; no system trust store modifications.
set -euo pipefail
umask 077
[[ $EUID != 0 ]] || { echo "Run as your desktop user, not root." >&2; exit 1; }
ip=${1:?Usage: bash scripts/tls.sh LAN_IP}
python3 - "$ip" <<'PY'
import ipaddress,sys
a=ipaddress.IPv4Address(sys.argv[1])
if a.is_unspecified or a.is_multicast or str(a)!=sys.argv[1]:raise SystemExit("Use a specific IPv4 address")
PY
state=${POP_STATE_DIR:-${XDG_STATE_HOME:-$HOME/.local/state}/pop}
[[ ! -L "$state" && ! -L "$state/tls" && ! -L "$state/lock" ]] || { echo "Refusing symlink state directory" >&2; exit 1; }
mkdir -p "$state/tls"; chmod 700 "$state" "$state/tls"
exec 9>"$state/lock"
flock -n 9 || { echo "Stop the running POP instance before changing TLS files." >&2; exit 1; }
cd "$state/tls"
for f in ca.key ca.crt server.key server.pem; do
  [[ ! -L "$f" ]] || { echo "Refusing symlink: $f" >&2; exit 1; }
done
tmp=$(mktemp -d .tls.XXXXXX)
trap 'rm -rf -- "$tmp"' EXIT
if [[ ! -e ca.key && ! -e ca.crt ]]; then
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -sha256 -days 1825 \
    -subj '/CN=POP local pairing CA' -addext 'basicConstraints=critical,CA:TRUE,pathlen:0' \
    -addext 'keyUsage=critical,keyCertSign,cRLSign' \
    -keyout "$tmp/ca.key" -out "$tmp/ca.crt"
  mv "$tmp/ca.key" ca.key; mv "$tmp/ca.crt" ca.crt
elif [[ ! -f ca.key || ! -f ca.crt ]]; then
  echo "Incomplete CA. Recover the matching CA files before proceeding." >&2; exit 1
fi
chmod 600 ca.key ca.crt
openssl x509 -checkend 86400 -noout -in ca.crt >/dev/null || { echo "CA expires soon; rotate it explicitly." >&2; exit 1; }
if [[ -f server.key && -f server.pem ]] &&
   openssl verify -CAfile ca.crt -verify_ip "$ip" -purpose sslserver server.pem >/dev/null 2>&1 &&
   openssl x509 -checkend 86400 -noout -in server.pem >/dev/null &&
   cmp -s <(openssl pkey -in server.key -pubout) <(openssl x509 -in server.pem -pubkey -noout); then
  :
else
  openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -sha256 \
    -subj "/CN=POP $ip" -keyout "$tmp/server.key" -out "$tmp/server.csr"
  cat > "$tmp/extensions" <<EXT
basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature
extendedKeyUsage=serverAuth
subjectAltName=IP:$ip
EXT
  openssl x509 -req -in "$tmp/server.csr" -CA ca.crt -CAkey ca.key \
    -set_serial "0x$(openssl rand -hex 16)" -days 365 -sha256 -extfile "$tmp/extensions" -out "$tmp/server.pem"
  openssl verify -CAfile ca.crt -verify_ip "$ip" -purpose sslserver "$tmp/server.pem"
  mv "$tmp/server.key" server.key; mv "$tmp/server.pem" server.pem
fi
chmod 600 server.key server.pem
printf 'Public CA certificate to transfer to your phone: %s/ca.crt\n' "$PWD"
openssl x509 -in ca.crt -noout -fingerprint -sha256
