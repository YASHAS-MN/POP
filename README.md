# POP — PC Over Phone

Lightweight LAN companion for Hyprland. Landscape Android browser, native Linux daemon. Separate from MAGELLAN. PhoneBox is not modified.

## Performance

Measured on a physical Ryzen 5 5600H laptop using the verified v1.0.0 release binary.

| Metric | Result |
| --- | ---: |
| Idle backend PSS | 2.85 MiB |
| Connected backend PSS | 3.01 MiB |
| Idle CPU (one logical CPU) | 0.00% measured |
| Connected CPU (one logical CPU) | 0.15% |
| Expanded CPU/RAM monitoring PSS | 3.21 MiB |
| Linux executable | 2.61 MiB |
| Staged Android APK | 65.33 KiB |

Compared with a historical PhoneBoxAgent observation of 134.85 MiB PSS, POP's connected backend showed **97.77% lower observed memory consumption**. Workloads differed; this is not a controlled comparison.

[Full performance report, C/Rust experiment and reproducibility commands](docs/BENCHMARKS.md).

## Getting started

New to POP? Follow the [installation and first-use guide](docs/RELEASE.md) for the Linux service, Android APK, secure pairing, controls and troubleshooting.

[Download POP v1.0.0](https://github.com/YASHAS-MN/POP/releases/tag/v1.0.0)

No compilation or GitHub account is required for the stable installation.

## Android 1.0.0

A separate, dependency-light Kotlin Android wrapper loads the existing POP
interface over trusted LAN HTTPS. Native landscape, immersive system bars,
display cutout protection and screen keep-awake; no Android background
service. The app has Internet and user-approved APK install permissions, no native JS bridge, and never
bypasses a TLS error. Back opens the server-address sheet (or dismisses the
power menu). The previously installed POP user CA is supported. Each app
needs a new one-time pairing because WebView and browser cookies are separate.
Download the signed Android APK and verified Linux x86_64 bundle from [POP v1.0.0](https://github.com/YASHAS-MN/POP/releases/tag/v1.0.0). See [release installation](docs/RELEASE.md) and [Android setup and security](docs/ANDROID.md).

**Known network limitation:** on the owner’s tested router, both devices needed to be on the same Wi-Fi band (2.4 GHz or 5 GHz). Cross-band connectivity depends on router configuration and is not guaranteed by POP. Do not disable firewall or TLS verification to work around it.

## v0.5 (development candidate)

New phone interface: five pages on pure black in neon purple, one swipe apart.

| Page | What it shows |
| --- | --- |
| Home | MAGELLAN logo, time, date, CPU, memory, graphics, battery, screen time, lock and power menu |
| Workspaces | Workspaces 1-10, open applications, quick launch |
| Today | Screen time by application, GitHub streak and the last 13 weeks |
| Performance | CPU and RAM; tap one to see usage by application |
| Music | Player, sound bars and timed lyrics when the song has them |

Swipe to change page. The layout distributes spare landscape space and respects
display cutouts. Tap the clock for fullscreen (the Android browser decides
whether system bars can be hidden; the installed PWA already requests fullscreen).
Tap the sound bars to start or stop them. The compact power icon opens a blurred
Shutdown/Reboot menu. Choose an action and tap it again to confirm within five
seconds; a fast double tap cannot confirm. Power actions require the local
`power` control mode. Suspend remains API-only.

**Lyrics use the internet.** When the music page is open, POP sends the title
and artist of the current song to [LRCLIB](https://lrclib.net), once per song,
using the local `curl`. Nothing else in POP contacts the internet. Without
`curl` or a connection the player simply stays in the centre.

Details and measurements: [architecture](docs/ARCHITECTURE.md#v05-phone-interface-and-app-usage).

## v0.4 (historical development candidate)

Activity tab: on-demand MPRIS playback status and controls (playerctl),
optional 16-band CAVA output spectrum, Noctalia screen time and cached
MAGELLAN GitHub streak. No new always-running background processes.
Existing single-phone pairing and desktop controls are unchanged.
See [validation and benchmarking](docs/ACTIVITY.md).

## v0.3 (historical development candidate)

Desktop controls, phone Shortcut Atlas, fixed local launchers, opt-in
confirmed power controls and connectivity/PWA diagnostics. See
[upgrade, local validation and benchmark instructions](docs/DESKTOP.md).
Existing v0.2.1 CA and paired session remain. No MAGELLAN or PhoneBox changes.

## v0.2.1 (development candidate)

Automatic user service, existing Avahi LAN hostname, same-CA TLS, local
on-demand QR, installable PWA and DHCP recovery on the configured interface.
No GUI redesign, no extra discovery service, no new remote controls.
See [installation, fallback, rollback and benchmark instructions](docs/CONNECTIVITY.md).

## v0.2 (owner-validated pairing and reconnection)

Rust + single-threaded Tokio + Axum, TLS via Rustls/ring. The original interface and CSS remain; telemetry now uses authenticated WebSockets, with reconnect and no background server polling. One remembered phone, expiring QR pairing, live workspaces and opt-in switching (1–10). Media, power, quick launch and window switching remain disabled. No autostart, root, shell commands from the phone, internet exposure or system modifications.

## Build

### Preferred for owner testing: prebuilt CI binary

Successful pushes to POP development branches publish the tested Linux x86_64
release executable as a commit-specific GitHub Actions artifact (30-day
retention). No runtime change or updater daemon. In the matching clean
worktree:

```sh
# Once, if gh is not already installed/authenticated:
sudo apt install gh
gh auth login
# For each new tested revision:
bash build.sh --ci
```

This downloads rather than compiles; use the existing service install/rollback
procedure after fetching. No certificate, pairing or live service is changed by
the downloader. See [prebuilt workflow](docs/PREBUILT.md).

### Source build (development/fallback)

```sh
sudo apt install --no-install-recommends rustc cargo openssl qrencode
bash build.sh
cargo test --manifest-path backend/Cargo.toml --locked
python3 tests/v02.py
```

Current stable Rust recommended (owner has 1.93.1). First build generates Cargo.lock if absent and downloads dependencies; subsequent builds use --locked. Keep the generated lockfile. The authoring container lacked Rust, but the Rust release build, unit test and end-to-end TLS/WSS/mock IPC tests passed in [GitHub CI](https://github.com/YASHAS-MN/POP/actions/runs/53105638625). Owner subsequently validated CA trust, pairing, browser/backend restarts and Wi-Fi reconnection. The legacy C source is unchanged and can still be built with `bash build-c.sh`; the complete v0.1 front/back-end is at commit `0a5e5543bb157a24ab3725ba360571b0cb1c5796`. The original C smoke test still runs with `bash tests/smoke.sh`.

## Pair your phone

1. Find the current LAN IPv4 with `ip -br -4 addr`. Choose the laptop's Wi-Fi/Ethernet LAN address, not loopback (e.g. the address in 192.168.x.x), and stop any old manual POP instance occupying port 8733.
2. Generate TLS locally: `bash scripts/tls.sh YOUR_LAN_IP`. It creates a private local CA and an IP-bound server certificate in `~/.local/state/pop/tls/` (or XDG_STATE_HOME). No trust store or boot configuration is touched.
3. Transfer **only ca.crt** to your personal phone over an already trusted path (e.g. USB). Verify the displayed SHA-256 fingerprint. Install it manually as a user CA on Android if you accept the trust implications. The CA private key can issue certificates, so protect it, never share it, and remove the CA from your phone when no longer using POP. Some Android/browser policies do not honor user-added CAs; verify Brave accepts the certificate. **Do not bypass certificate warnings**. If browser trust fails, stop and resolve it before pairing.
4. Launch in a Hyprland terminal, as a normal user:

```sh
bash scripts/run.sh YOUR_LAN_IP
```

QR appears automatically for a new pairing and expires within 5 minutes or after use. Scan it on your phone; no token typing. The browser remembers the session via a secure cookie, and can open the same base HTTPS URL after restarts. One paired browser at a time; RC2 remembers trust until revoked (renewable browser cookie). To pair again: stop POP and launch with `--pair`. To invalidate the existing pairing immediately: stop POP and launch with `--revoke`. Never share the QR, private keys or pairing link. Avoid terminal logs that capture pairing credentials.

The port is still 8733 by default. If your firewall already permits this port from your trusted local subnet, no change is needed. Never forward the port to the internet or disable the firewall.

### Optional workspace switching

Default is read-only desktop state. After verifying HTTPS, authentication, and the desktop tab, restart with:

```sh
bash scripts/run.sh YOUR_LAN_IP --enable-workspace-switch
```

Only workspace numbers 1–10 are exposed. No power actions, command strings, window switching or exec endpoints. Run from the actual Hyprland session; Cinnamon is unsupported. Stop at any time with Ctrl+C. Network IP changes require a fresh IP-bound leaf (script generates one) and new browser pairing for the new origin; the local CA can be reused.

## Resource engineering

Measured **v0.1 Rust prototype** on owner's laptop: 1.221 MiB idle PSS, 1.291 MiB active HTTP, 1.368 MiB active WS (two 30s rounds, 2.5s request interval, no TLS). C active 0.171 MiB. The owner measured v0.2 idle 2.476 MiB and active WSS 2.680 MiB PSS; see CONNECTIVITY.md for v0.2.1 validation.

```sh
python3 tests/benchmark_v02.py --seconds 60 --rounds 2
```

This uses temporary isolated loopback TLS state and a mock compositor, no root, no modification to your live pairing/session. Measure again on the actual phone with `pidstat` and PSS. See [architecture](docs/ARCHITECTURE.md) and [benchmark decision](docs/BENCHMARKS.md). Key goals: under 5 MiB normal PSS where practical, 10 MiB budget as features grow. No dGPU wakeups; verify runtime_status without nvidia-smi.

## Rollback

Ctrl+C stops POP. No services installed. To return to fully working v0.1 with its original GUI, test the historical commit in a separate worktree. Keep PhoneBox until full feature parity. Remove the POP user CA from your phone if abandoning v0.2; its private local data is outside the repo. No modifications to MAGELLAN, Noctalia, system boot or Hyprland configuration.

### RC2 Android rolling candidate

Adaptive landscape pages, eight-digit pairing code, permanent server trust and local revocation. Owner-signed APK updates are staged from CI using `bash scripts/android-update.sh` and explicitly installed from the Android Back menu. See [Android setup and signing](docs/ANDROID.md). This was a historical release candidate.

### RC3 dashboard refinement

Original clock, label and button proportions return, with a left-shifted compass and Home-only rotating arc, root-filesystem capacity and live WSS status. Workspace rows have an explicit double-tap graceful close control (locally enabled desktop controls only). Tap GitHub streak for a 365-day cached heatmap; missing days remain unknown, and POP makes no new GitHub requests. Music remains as RC2. The native version increments to 3 for owner-signed rolling-update validation. Physical phone layout, upgrade persistence and resource measurements still require owner validation.


### RC4 reliability

The partial compass arc and its diamond trail sit in a CSS-animated HTML container with static SVG artwork (RC4 animation compatibility patch); it stops off Home
and respects system reduced-motion settings. Managed Linux installs listen for
kernel IPv4 address events on the existing Tokio runtime. If the selected
interface's primary global IPv4 changes, systemd restarts POP and prepares a
matching leaf certificate under the same CA. No extra watcher process or idle
polling. Hostname-based sessions retain the same origin; if using a literal
IP that changes, configure the new address and pair that new origin if needed.
Android retries foreground load failures at most three times per recovery
attempt and reacts to network availability; TLS errors are always cancelled.

Physical benchmarks (prebuilt binary; do not rebuild):
```sh
python3 tests/benchmark_service.py idle --seconds 60    # phone closed
python3 tests/benchmark_service.py active --seconds 60  # phone on Home
python3 tests/benchmark_link.py --seconds 60            # stable Home connection
```
The link benchmark reports TCP payload rates for stable established sockets
and separately measures local verified HTTPS, not phone RTT. Time the phone's
reconnection manually after toggling Wi-Fi and switching bands. The CI
network-change test creates a temporary dummy interface on the hosted runner;
do not run it on your regular laptop. The owner confirmed physical Wi-Fi reconnection, reboot persistence and in-place APK updates. The animation works on the owner’s older Android with developer Animator duration scale set to 1x. Hosted CI benchmarks do not substitute for detailed physical resource measurements.

The orbit direction is reversed so the diamond leads the solid arc, retaining a 60-second cycle. On Android, Animator duration scale Off can suppress motion; use the default 1x when motion is desired. POP still respects reduced motion.
