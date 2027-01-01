# POP v0.2.1 — automatic connectivity (candidate)

Owner validated v0.2 Android CA trust, one-use QR, browser/backend restart
persistence and Wi-Fi reconnect. No main-branch merge until device checks.
This release does not enable new desktop actions.

## One-time installation

On Mint, stop old manual POP (Ctrl+C), then from the v0.2.1 checkout:

    bash build.sh
    cargo test --manifest-path backend/Cargo.toml --locked
    python3 tests/v02.py
    python3 tests/v021.py
    ip -br -4 addr
    bash scripts/service.sh install wlo1

Replace wlo1 only if your LAN interface differs. The helper obtains the actual
Avahi FQDN through existing system D-Bus (no extra daemon, no system config).
If Avahi is unavailable, use an existing router/local DNS hostname:
`bash scripts/service.sh install wlo1 laptop.example.lan`.
That name must actually resolve on Android. POP does not create DNS records or
rename your computer. No firewall or CA trust changes. The systemd user service
starts on user-manager activation (normally login, not necessarily power-on
before login). It does not enable lingering. It starts offline with DNS-only TLS
if no address is available. Config is stored in ~/.local/share/pop-v021/config;
the installed executable and assets are copies, not linked to the worktree.

Open the printed HTTPS hostname on Brave. If it resolves and the existing
trusted CA validates the certificate, run:

    bash scripts/service.sh pair

Scan once. **Existing IP pairing is kept until a fresh ticket is redeemed.**
Host-only cookies are deliberately not transferred across origins: pairing
once on the hostname replaces the prior IP session. The 30-day session lifetime
is unchanged. Keep the existing Android CA; never copy its private key or
bypass certificate warnings. All commands operate as the desktop user. New
pairing tickets are generated with SIGUSR1, displayed only from local terminal,
not written to the system journal. Private transient ticket file is 0600 and
removed on retrieval or redemption; ticket expires in 5 minutes.

Brave: use browser menu > Install app/Add to Home screen if offered. The
manifest requests standalone landscape mode; Android may still show a shortcut
or ignore orientation lock. Service worker only caches static public shell,
never metrics, session API, or credentials. If offline, shell may load and
display reconnect status; live telemetry still needs network.

## Secure fallback

Android/Brave .local resolution differs by device/network. Verify on-device;
mDNS is not a guarantee. If it fails, keep TLS using the current IP:

    bash scripts/service.sh refresh
    bash scripts/service.sh pair --ip

Refresh restarts POP to issue a leaf containing the current IP and DNS name
under the same CA. A router DHCP reservation can keep the IP fallback stable.
Alternatively use a hostname supplied by your router DNS and reinstall with
that name. Browser origin changes require one new QR; no automatic forwarding
of credentials across origins. Never accept a wrong-name certificate. If the
hostname changes (collision, renaming), reinstall with actual new name.

## Lifecycle

    bash scripts/service.sh status
    bash scripts/service.sh stop
    bash scripts/service.sh start
    bash scripts/service.sh restart
    journalctl --user -u pop.service -n 40 --no-pager
    bash scripts/service.sh uninstall

Uninstall keeps CA + session files and removes only this service and its
installed copies. To roll back, launch v0.2 manually from its checkout.
If you paired on a different origin, re-pair the old origin once.
No MAGELLAN/PhoneBox edits. No extra service/mDNS publication, terminal, persistent
scanner or timer. The managed server binds IPv4 wildcard only in interface
mode, then rejects connections before TLS unless their destination is an address
currently assigned to the chosen interface and the peer is in its private or
link-local IPv4 subnet. TCP handshake may still be visible on other interfaces;
keep existing scoped firewall (8733 on trusted LAN only), no port forwarding.
No automatic roam to a different NIC; reinstall to change interface. Host
and Origin must match one explicit authorized hostname/IP, even with TLS.
No hostname update or CA renewal while the service is running; leaf refreshed
at start/refresh. If Hyprland environment is not imported by user manager,
desktop status may be unavailable; from a Hyprland terminal:
`systemctl --user import-environment HYPRLAND_INSTANCE_SIGNATURE; systemctl --user restart pop.service`.
Do not modify session startup solely for POP.

## Validation

1. Open hostname, pair, close/reopen Brave; verify dashboard.
2. Stop/start service and reboot/log in; confirm pairing survives.
3. Toggle laptop Wi-Fi, reopen the saved hostname; check recovery.
4. If possible test a DHCP address change, without changing router security.
5. Verify IP fallback with trusted certificate and new pairing only if needed.
6. Check GPU PCI runtime_status before/after idle (do not use nvidia-smi).
7. Check desktop tab (read-only). No new remote controls.

## Benchmarks

v0.2 laptop results (2 x 30 sec, loopback): idle PSS 2.476 MiB, connected
idle 2.628 MiB, active 2.680 MiB, 0.083% one-core active CPU, 1 thread.
v0.2.1 target <5 MiB normal PSS; actual managed laptop measurement pending.

    python3 tests/benchmark_v02.py --seconds 30 --rounds 2
    bash scripts/service.sh stop
    python3 tests/benchmark_service.py baseline --seconds 60
    bash scripts/service.sh start
    # Close phone dashboard for idle, then open active Overview for active.
    python3 tests/benchmark_service.py idle --seconds 60
    python3 tests/benchmark_service.py active --seconds 60

Repeat in alternating order under same power/network/workload. Baseline and
service samples include existing Avahi and systemd-resolved where present,
not just POP. Root-owned daemon PSS can be unreadable; report null plus
readable RSS/CPU instead; do not treat null as zero. Existing discovery daemons
also serve other apps; deltas are noisy and not necessarily caused by POP.
Context switches are proxies, not hardware wakeups. Loopback test excludes
physical Wi-Fi, phone renderer and energy consumption. No on-device results
are fabricated; separately verify client recovery, startup and battery effects.
