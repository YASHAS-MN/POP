#!/usr/bin/env bash
set -euo pipefail
umask 077
[[ $EUID != 0 ]] || { echo "Run as desktop user, not root." >&2; exit 1; }
root=$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)
dest=$HOME/.local/share/pop-v021
unit=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/pop.service
cmd=${1:-status}; shift || true
load() {
  [[ -f "$dest/config" ]] || { echo 'POP service not installed.' >&2; exit 1; }
  mapfile -t cfg < "$dest/config"
  [[ ${#cfg[@]} == 3 ]] || exit 1
  iface=${cfg[0]} host=${cfg[1]} state=${cfg[2]}
}
current_ip() { ip -4 -o addr show dev "$iface" scope global | awk 'NR==1 {split($4,a,"/");print a[1]}'; }
case $cmd in
  install)
    iface=${1:?Usage: bash scripts/service.sh install INTERFACE [DNS_HOSTNAME]}
    [[ $iface =~ ^[a-zA-Z0-9_.-]{1,15}$ && $iface != lo && -d /sys/class/net/$iface ]] || { echo 'Choose your LAN interface (e.g. wlo1).' >&2; exit 1; }
    host=${2:-}
    if [[ -z $host ]]; then
      # Use the actual Avahi name, including conflict suffixes, not a guessed alias.
      host=$(busctl --system call org.freedesktop.Avahi / org.freedesktop.Avahi.Server GetHostNameFqdn 2>/dev/null | sed -n 's/^s "\([^"]*\)"$/\1/p' || true)
      [[ -n $host ]] || { echo 'Existing Avahi unavailable; supply a hostname already resolvable on your LAN, or a router DNS name.' >&2; exit 1; }
    fi
    state=${POP_STATE_DIR:-${XDG_STATE_HOME:-$HOME/.local/state}/pop}
    python3 - "$host" "$state" <<'PY'
import pathlib,re,sys
host,state=sys.argv[1:]
assert len(host)<=253 and "." in host and all(re.fullmatch(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?",x) for x in host.split(".")), "Invalid lowercase DNS hostname"
assert pathlib.Path(state).is_absolute() and "\n" not in state, "State path must be absolute"
PY
    [[ -x "$root/backend/target/release/pop" ]] || { echo 'Run bash build.sh first.' >&2; exit 1; }
    [[ ! -e $dest && ! -L $dest && ! -e $unit && ! -L $unit ]] || { echo 'Existing installation found. Uninstall first (pairing is retained).' >&2; exit 1; }
    command -v qrencode >/dev/null || { echo 'Install qrencode first.' >&2; exit 1; }
    command -v openssl >/dev/null
    systemctl --user show-environment >/dev/null
    if [[ -n $(ss -H -ltn 'sport = :8733') ]]; then echo 'Stop the old POP server on port 8733 first.' >&2; exit 1; fi
    mkdir -p "$dest/scripts" "$(dirname "$unit")"
    trap 'systemctl --user disable --now pop.service >/dev/null 2>&1 || true; rm -f -- "$unit"; rm -rf -- "$dest"; systemctl --user daemon-reload || true' ERR
    install -m 700 "$root/backend/target/release/pop" "$dest/pop"
    cp -a "$root/web" "$dest/web"
    install -m 700 "$root/scripts/"{tls,service-run,service}.sh "$dest/scripts/"
    printf '%s\n%s\n%s\n' "$iface" "$host" "$state" > "$dest/config"
    install -m 600 "$root/scripts/pop.service" "$unit"
    install -m 600 "$root/scripts/pop.service" "$dest/scripts/pop.service"
    # Current session only; no modifications to Hyprland config.
    if [[ -n ${HYPRLAND_INSTANCE_SIGNATURE:-} ]]; then systemctl --user import-environment HYPRLAND_INSTANCE_SIGNATURE; fi
    systemctl --user daemon-reload
    systemctl --user enable --now pop.service
    trap - ERR
    printf 'POP installed: https://%s:8733/\n' "$host"
    echo 'Use bash scripts/service.sh pair for a new hostname pairing.'
    ;;
  doctor)
    load
    ip=$(current_ip || true)
    printf 'Hostname: %s\nIPv4: %s\n' "$host" "${ip:-unavailable}"
    systemctl --user is-active pop.service || true
    systemctl is-active avahi-daemon || true
    getent ahostsv4 "$host" || true
    ss -ltn 'sport = :8733'
    if [[ -n $ip ]]; then
      echo '=== TLS via hostname (local DNS bypass, CA still verified) ==='
      curl --noproxy '*' --cacert "$state/tls/ca.crt" --resolve "$host:8733:$ip" --connect-timeout 3 --max-time 5 --fail --silent --show-error "https://$host:8733/health" || true
      echo '=== TLS via IP (CA verified) ==='
      curl --noproxy '*' --cacert "$state/tls/ca.crt" --connect-timeout 3 --max-time 5 --fail --silent --show-error "https://$ip:8733/health" || true
    fi
    echo 'Android DNS and reachability must be checked from Android. Existing firewall is unchanged.'
    ;;
  controls)
    load
    case ${1:-} in off|desktop|power) ;; *) echo 'Usage: service.sh controls off|desktop|power' >&2; exit 1;; esac
    printf '%s\n' "$1" > "$dest/controls"
    if [[ -n ${HYPRLAND_INSTANCE_SIGNATURE:-} ]]; then systemctl --user import-environment HYPRLAND_INSTANCE_SIGNATURE; fi
    systemctl --user restart pop.service
    echo "POP local control mode: $1"
    ;;
  status)
    load; printf 'Hostname: https://%s:8733/\n' "$host"
    printf 'Current LAN IPv4: %s\n' "$(current_ip || true)"
    systemctl --user status pop.service --no-pager
    ;;
  start|stop|restart) systemctl --user "$cmd" pop.service ;;
  refresh)
    # Refresh IP SAN for fallback; stable hostname needs no refresh.
    load; systemctl --user restart pop.service; printf 'Current LAN IPv4: %s\n' "$(current_ip || true)"
    ;;
  pair)
    load
    [[ ${1:-} == "" || ${1:-} == "--ip" ]] || exit 1
    if [[ ${1:-} == --ip ]]; then
      ip=$(current_ip); [[ -n $ip ]] || { echo 'No LAN IPv4.' >&2; exit 1; }
      if ! openssl verify -CAfile "$state/tls/ca.crt" -verify_ip "$ip" -purpose sslserver "$state/tls/server.pem" >/dev/null 2>&1; then
        systemctl --user restart pop.service
      fi
    fi
    systemctl --user is-active --quiet pop.service
    for ((i=0;i<100;i++)); do
      pid=$(systemctl --user show pop.service -p MainPID --value)
      if [[ $pid =~ ^[1-9][0-9]*$ && $(readlink "/proc/$pid/exe" || true) == "$dest/pop" && -f "$state/managed-ready" && $(<"$state/managed-ready") == "$pid" ]]; then break; fi
      sleep .1
    done
    [[ -f "$state/managed-ready" && $(<"$state/managed-ready") == "$pid" && $(readlink "/proc/$pid/exe" || true) == "$dest/pop" ]] || { echo 'POP not ready; check status.' >&2; exit 1; }
    # Signal only our managed process, wait for the fresh private ticket.
    rm -f -- "$state/pair-url"
    systemctl --user kill --kill-who=main --signal=USR1 pop.service
    for ((i=0;i<50;i++)); do [[ -s "$state/pair-url" ]] && break; sleep .1; done
    [[ -s "$state/pair-url" ]] || { echo 'No pairing ticket received; check service status.' >&2; exit 1; }
    url=$(<"$state/pair-url")
    rm -f -- "$state/pair-url"
    if [[ ${1:-} == --ip ]]; then
      ip=$(current_ip); [[ -n $ip ]] || { echo 'No LAN IPv4.' >&2; exit 1; }
      openssl verify -CAfile "$state/tls/ca.crt" -verify_ip "$ip" -purpose sslserver "$state/tls/server.pem" >/dev/null || { echo 'Run service.sh refresh before IP pairing.' >&2; exit 1; }
      url="https://$ip:8733/#${url##*#}"
    fi
    token=${url##*#}
    [[ $token =~ ^[0-9a-f]{64}$ ]] || { echo 'Invalid ticket.' >&2; exit 1; }
    printf 'Server address: %s\nPairing code (8 digits, five attempts): %08d\n' "${url%%#*}" "$((16#${token:0:8} % 100000000))"
    printf 'Private one-time pairing QR (expires in 5 minutes):\n%s\n' "$url"
    printf '%s' "$url" | qrencode -t ANSIUTF8
    ;;
  revoke)
    load
    systemctl --user is-active --quiet pop.service
    systemctl --user kill --kill-who=main --signal=USR2 pop.service
    echo 'Revocation requested; pair again only when needed.'
    ;;
  uninstall)
    load
    [[ -f $unit ]] && cmp -s "$unit" "$root/scripts/pop.service" 2>/dev/null || {
      # Installed helper can be used from its own directory, even after repo changes.
      grep -Fxq 'ExecStart=/bin/bash "%h/.local/share/pop-v021/scripts/service-run.sh"' "$unit" || { echo 'Refusing to remove unrecognized unit.' >&2; exit 1; }
    }
    systemctl --user disable --now pop.service
    rm -- "$unit"; systemctl --user daemon-reload
    rm -rf -- "$dest"
    rm -f -- "$state/pair-url" "$state/managed-ready"
    echo 'Service removed. Existing CA and paired session retained; firewall and other applications untouched.'
    ;;
  *) echo 'Usage: service.sh install INTERFACE [DNS_HOSTNAME] | status | doctor | controls off|desktop|power | start | stop | restart | refresh | pair [--ip] | revoke | uninstall'; exit 1 ;;
esac
