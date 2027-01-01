# POP v0.3 candidate

Stacked on v0.2.1; not a production release. Activity/media/screen time/GitHub
remain v0.4 work. Original CSS palette and overview/vitals layout retained.

## Upgrade (keep existing CA and session)

From previously installed v0.2.1 checkout, stop/remove only POP:
`bash scripts/service.sh uninstall`. This retains ~/.local/state/pop,
including private CA and the paired session. Build v0.3 and install using
same interface and hostname as before (e.g. `bash scripts/service.sh install wlo1`).
If a different origin is chosen the browser needs one new QR, not a new CA.
Do not delete ~/.local/state/pop.

    bash build.sh
    cargo test --manifest-path backend/Cargo.toml --locked
    python3 tests/v02.py
    python3 tests/v021.py
    python3 tests/v03.py
    bash scripts/service.sh install wlo1
    bash scripts/service.sh doctor
    bash scripts/service.sh controls desktop

The default is read-only. Three local modes: off, desktop, power (desktop
plus power). Changing mode restarts the service; no pairing files altered.
Power remains off unless the owner runs `bash scripts/service.sh controls power`.
Use `controls off` to revoke desktop control immediately via restart.
The older service install path pop-v021 is intentionally retained for compatibility.
If an update is rolled back, uninstall v0.3 and reinstall v0.2.1, keeping state.

## Connectivity

`service.sh doctor` reports service/port/Avahi, local IPv4 resolution and both
CA-verified HTTPS probes on the actual LAN IPv4, not loopback. A successful
hostname probe with --resolve proves TLS/name and listener, not phone DNS.
If Brave cannot resolve .local, `service.sh pair --ip` is the secure fallback
and now refreshes IP SAN automatically if needed. No router forwarding or
firewall changes, no DNS renaming. The fallback may require a fresh QR because
cookies are host-only. Router DHCP reservation/local DNS may be useful.
IPv4 LAN only; on dual-stack networks Android behavior varies. mDNS cannot be
guaranteed from a browser. For a stable routable local DNS name, configure it
on the router and install POP with that exact hostname. No TLS bypass.

The PWA manifest already had Chromium's required fields. The new footer
Install app button uses the browser's install prompt when offered; otherwise
reports secure-context and service-worker status and explains menu/bookmark
fallback. Shell worker version bumped, static shell fetches omit credentials;
no API/WS caching. Brave may decline to install an app even when HTTPS and
service worker work. Do not weaken HTTPS; use bookmark/fullscreen or test
Chrome/Samsung Internet if desired. Installed app and normal browser may have
different session storage policies. Actual Android installability not verified.

## Desktop features and security

- Workspace numbers 1–10: current and occupied information from Hyprland IPC.
- Open mapped nonhidden windows: class and workspace (not private titles),
  focus by validated hexadecimal address rechecked against live clients.
- Fixed local launch IDs: GNOME Terminal, Chrome, Obsidian desktop entry, Zed, Nemo.
  No arbitrary remote executable/args, no custom GUI launcher configuration yet.
- PC Atlas runs existing ~/.config/magellan-atlas/magellan-atlas. Phone Atlas
  shows bounded live j/binds list, with modifiers and generic action labels;
  arbitrary exec arguments, paths and user descriptions not exposed.
- Show Desktop uses named desktop workspace / previous, as existing helper.
- Night light requests Noctalia's native `nightlight-force-toggle` instead of
  the owner's older Redshift helper. First press forces night light on, second
  returns to the configured schedule (which may still be on after sunset).
- Obsidian uses `gtk-launch md.obsidian.Obsidian` to follow the locally installed
  desktop entry, including the owner's existing X11/Electron launcher override.
  Both fixes require physical validation; Hyprland's exec acknowledgment alone
  does not prove that a child command succeeded.
- Lock uses existing noctalia msg session lock. No unlock action.
- All fixed dispatch exec command strings come from local code, not phone input.
  Success means compositor accepted request, not proof a child application opened.
- Hyprland socket falls back to one owned socket when manager environment absent;
  ambiguous sessions fail closed. Import signature and restart if needed:
  `systemctl --user import-environment HYPRLAND_INSTANCE_SIGNATURE`.
- Power controls are separately locally opted in. Phone requests a 20-second
  one-use nonce bound to current authenticated session and action; browser asks
  for explicit confirmation. Invalid/replayed confirmations rejected. Backend
  invokes fixed /usr/bin/systemctl with no shell, no sudo, no password prompt;
  logind/polkit permissions/inhibitors apply. No force flags. A deliberately
  authenticated API client can request and confirm; this is an accidental-action
  safeguard, not protection from theft of a paired browser session.
- API actions require existing Host/Origin + secure cookie; bounded bodies,
  action rate limits. No internet exposure, no new residential daemon.
  Do not enable power until physical device validation is complete.

## Tests and measurements

CI runs original C smoke, Rust unit tests, v0.2 TLS/WSS regressions, v0.2.1
hostname/wss/PWA tests, v0.3 mock compositor commands and invalid/replayed
power challenge tests. It never issues a valid power confirmation; real
suspend/restart/shutdown must be verified by owner only when work is saved.
No production MAGELLAN changes or launches in test fixtures.

    python3 tests/benchmark_desktop.py --seconds 30
    python3 tests/benchmark_v02.py --seconds 30 --rounds 2
    python3 tests/benchmark_service.py idle --seconds 60
    python3 tests/benchmark_service.py active --seconds 60

For actual desktop workload leave phone Desktop tab visible with controls
enabled during active test, then repeat using Overview tab. Baseline with POP
stopped includes preexisting discovery daemons; compare with same power and
network conditions. Do not compare mock compositor latency with phone LAN
latency. Idle service does no extra polling, desktop queries only while the
tab is visible. Shell/PWA and Android browser resources are not included in PC
PSS; measure compositor/launchers separately if assessing total cost. The 5s
CI smoke is only a sanity check, not laptop measurements.
