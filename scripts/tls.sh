#!/usr/bin/env bash
# Local CA and IP-bound leaf; no system trust store modifications.
set -euo pipefail
umask 077
[[ $EUID != 0 ]] || { echo "Run as your desktop user, not root." >&2; exit 1; }
ip=${1:?Usage: bash scripts/tls.sh LAN_IP_OR_DASH [HOSTNAME]}
host=${2:-}
python3 - "$ip" "$host" <<'PY'
import ipaddress,re,sys
ip,host=sys.argv[1:]
if ip != "-":
    a=ipaddress.IPv4Address(ip)
    if a.is_unspecified or a.is_multicast or str(a)!=ip:raise SystemExit("Use a specific IPv4 address")
if host and (len(host)>253 or not all(re.fullmatch(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?",s) for s in host.split(".")) or "." not in host):
    raise SystemExit("Invalid lowercase DNS hostname")
if ip=="-" and not host:raise SystemExit("A hostname or IPv4 address is required")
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
verify_leaf() {
  local cert=$1
  openssl verify -CAfile ca.crt -purpose sslserver "$cert" >/dev/null 2>&1 &&
    { [[ $ip == - ]] || openssl verify -CAfile ca.crt -verify_ip "$ip" -purpose sslserver "$cert" >/dev/null 2>&1; } &&
    { [[ -z $host ]] || openssl verify -CAfile ca.crt -verify_hostname "$host" -purpose sslserver "$cert" >/dev/null 2>&1; }
}
if [[ -f server.key && -f server.pem ]] &&
   verify_leaf server.pem &&
   openssl x509 -checkend 86400 -noout -in server.pem >/dev/null &&
   cmp -s <(openssl pkey -in server.key -pubout) <(openssl x509 -in server.pem -pubkey -noout); then
  :
else
  san=""
  [[ -z $host ]] || san="DNS:$host"
  if [[ $ip != - ]]; then san="${san:+$san,}IP:$ip"; fi
  openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -sha256 \
    -subj "/CN=POP server" -keyout "$tmp/server.key" -out "$tmp/server.csr"
  cat > "$tmp/extensions" <<EXT
basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature
extendedKeyUsage=serverAuth
subjectAltName=$san
EXT
  openssl x509 -req -in "$tmp/server.csr" -CA ca.crt -CAkey ca.key \
    -set_serial "0x$(openssl rand -hex 16)" -days 365 -sha256 -extfile "$tmp/extensions" -out "$tmp/server.pem"
  verify_leaf "$tmp/server.pem"
  mv "$tmp/server.key" server.key; mv "$tmp/server.pem" server.pem
fi
chmod 600 server.key server.pem
printf 'Public CA certificate to transfer to your phone: %s/ca.crt\n' "$PWD"
openssl x509 -in ca.crt -noout -fingerprint -sha256
