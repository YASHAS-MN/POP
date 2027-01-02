# POP architecture (v0.2 candidate)

## Design

```text
Phone landscape browser
  HTTPS: fixed assets, pairing, session, desktop query, optional workspace switch
  WSS: request "metrics" every 2.5s only while telemetry page visible
                |
Rustls/ring -> Hyper HTTP/1 -> Axum -> single-threaded Tokio executor
                |                 |
       auth/session store      procfs/sysfs (on demand, 1s cache)
                                  |
                              Hyprland command socket (on demand)
```

No separate reverse proxy, Node service, Electron, database, audio process or separate event watcher. HTTP connections limited to 16; upgraded WS sessions limited to 4. TLS handshake and HTTP header deadlines 5s; request body <=1 KiB, WS request <=64 bytes; stale telemetry WS closes after 15s. No server periodic telemetry timer. Browser backs off reconnection from 1s to 15s and closes WSS when hidden or on another tab. Desktop data requested only when its tab is visible. Sysfs reads and session persistence are synchronous small operations; slow resources can block executor. Hyprland socket operations async, capped at 512 KiB and 500 ms. No compositor configuration writes.

## Security model

Specific LAN IPv4 bind only; no plaintext listener or insecure fallback. IP-bound ECDSA server cert signed by user-owned local CA; verify CA fingerprint on phone and use browser trusted HTTPS, not certificate-warning bypass. CA private key remains local and must be protected. User-CA trust can have broad effects on apps accepting it. No automatic trust installation, no root, no internet port forwarding. Pairing URL fragment carries random 256-bit one-time ticket from /dev/urandom; browser removes fragment, submits JSON over TLS. Ticket expires after five minutes, never persisted; fresh startup with --pair replaces pending ticket. A successful pairing replaces prior device session. Session random 256-bit credential stored browser-side as host-only Secure/HttpOnly/SameSite=Strict cookie, server stores SHA-256 digest and revocable lifetime marker (RC2; old valid sessions migrate) in mode 0600 file (directory 0700, single instance flock). Atomic replacement; old credentials rejected. New or revoked session invalidates prior WS on next client message; no spontaneous telemetry. Cookie not in URLs or local/sessionStorage. Exact Host and Origin checks on mutations and WS; no CORS. Session cookie is checked on all private API queries and every incoming WS message. QR generated using local qrencode once when needed (no phone-driven exec). Revoke via local managed SIGUSR2, --revoke restart or authenticated same-origin logout API; no GUI logout yet.

API:
- GET /, /index.html, /app.css, /app.js, /health: public TLS assets/health.
- GET /api/session, /api/metrics, /api/desktop: valid cookie.
- POST /api/pair: exact origin, JSON ticket, single use.
- POST /api/logout: valid cookie, exact origin.
- POST /api/workspace: valid cookie, exact origin, locally enabled flag, integer workspace 1–10, rate-limited, fixed IPC format.
- GET /api/ws: exact origin and valid cookie before upgrade; text "metrics" only, no arbitrary actions.

Not a hardened internet service. Local-user compromise, stolen trusted phone, CA compromise and malicious same-origin scripts outside threat model. No remote shutdown, suspend, app execution, night light or arbitrary shell. Limited rate controls and connection caps mitigate casual misuse, not a comprehensive DoS defense. A formal security review is still pending.

## Feature status

- Ambient / hardware retained; NVIDIA status now selects display-class PCI device, not HDMI audio; only reads runtime_status (verify sleep on actual laptop). Interface-change network delta reset corrected. Other sensor selection heuristics retained.
- Desktop: active workspace, occupied workspaces 1–10 and mapped client count, no private window title data. Optional workspace switch through /dispatch workspace ID, not a shell.
- Window selection/app launch/Atlas/show desktop/night light/power/media/spectrum/screen time/GitHub remain planned. Existing page layout/CSS preserved.
- No autostart or changes to MAGELLAN, PhoneBox, login or boot.

## Validation and limitations

Existing C baseline is preserved in Git history and src/ untouched; build-c.sh builds it. New JS expects TLS so use old commit for complete C/browser pairing. Static checks and CA generation verified in authoring environment; Rust compiler absent there. [GitHub CI run 53105638625](https://github.com/YASHAS-MN/POP/actions/runs/53105638625) passed the release build, auth unit test, and HTTPS/WSS/persistence/revocation/mock Hyprland tests. CI reported a Rustls builder deprecation warning, not a build failure. Cargo.lock is generated on the first owner build; commit it after verification. Actual Android trust, reconnect across Wi-Fi loss, real Hyprland IPC and dGPU sleep must be checked on owner machine. See BENCHMARKS.md. Do not claim full feature parity or measured v0.2 overhead until validated.

## v0.2.1 managed connectivity

See [CONNECTIVITY.md](CONNECTIVITY.md). Manual IPv4 mode remains. Managed
mode uses one IPv4 listener and checks local destination/peer subnet against
the explicitly selected interface on each accept (getifaddrs; no timer).
Hostname TLS reuses the existing CA; the actual Avahi name is obtained during
installation. A DNS-only leaf is valid without an address; new addresses work
for the stable hostname without restart. IP fallback is refreshed on demand; RC4 managed installs also restart on selected IPv4 changes.
Strict same-origin Host/Origin checks apply to both explicit hosts. Systemd
starts and monitors one process. Local SIGUSR1 issues a private expiring ticket;
no token in journal. PWA caches only public static assets. Host-only cookies
remain origin-isolated. No POP discovery daemon or new dependencies in Rust.

## v0.3 desktop actions

See [DESKTOP.md](DESKTOP.md). Local opt-in flags gate all actions.
One current-thread Tokio runtime, direct Unix IPC, fixed local dispatch
allowlist, validated live window addresses. Power separately gated with
one-use action/session-bound expiry challenge and direct systemctl subprocess
(no privilege escalation, no shell). Fixed app/Noctalia/MAGELLAN launches use
the compositor's graphical environment. Obsidian uses its desktop entry;
night light uses Noctalia's native force toggle. No new background task.

## Build and delivery

CI builds once with the unchanged release profile on Ubuntu 24.04 x86_64,
runs tests, and uploads the binary, commit, glibc version and SHA-256 checksum.
Owner checkouts can fetch the exact successful push artifact without invoking
Cargo. Artifact integrity verification is not independent code signing; trust
the repository and GitHub Actions run. No binaries committed to Git, no
third-party updater process, no automatic self-update, and no runtime overhead.
See [PREBUILT.md](PREBUILT.md).


## v0.4 on-demand activity

The Activity tab asks for MPRIS metadata every 5 seconds and local productivity
data every 30 seconds, only while visible. Existing desktop opt-in and the
single paired cookie gate these endpoints. The backend runs playerctl with
fixed arguments and bounded output/deadline. Screen time uses Noctalia's
daily hourly totals; GitHub uses the configured dial cache, never the network.
Files are bounded; missing/stale data is not represented as zero. CAVA runs
only on an explicit authenticated WSS request, once at a time, at 10 FPS
with 16 bounded amplitude values; visibility change closes the connection,
and a 7-second client lease also ends capture on network loss. No new Rust
libraries or permanent processes, and no changes to MAGELLAN or PhoneBox.
Physical audio, resource usage and Android UI still need owner validation.
See [ACTIVITY.md](ACTIVITY.md).

## v0.5 phone interface and app usage

`web/` is five full-screen sections in a native scroll-snap row, each drawn on
a responsive logical stage with an 892 x 412 minimum, uniformly scaled and extended to fill the usable landscape viewport. One 2.5 s timer asks only for the data
of the page that is open; a hidden browser asks for nothing. The moving parts
of the logo are separate layers, so the phone composites them instead of
redrawing the picture. The layout shifts by up to 3 px each minute against OLED
burn-in, and the page holds a screen wake lock while it is visible.

New authenticated GET routes, all behind the local desktop-controls opt-in:

- `/api/usage/cpu`, `/api/usage/ram`: top five applications and the remainder.
  Read from `/proc` on a blocking thread, only while that side is open on the
  phone. Program names and totals only, never command lines or window titles.
  Memory is PSS for the user's processes of 16 MiB or more, resident minus
  shared for the rest. "System" is anything whose program cannot be read.
- `/api/lyrics`: timed lyrics for the song playing on the PC. The phone cannot
  supply the search. A fixed `curl` argument list (HTTPS only, no redirects,
  6 s, 768 KiB) queries LRCLIB with percent-encoded title and artist. Only a
  recording within 4 s of the same length is accepted. The last song is kept
  in memory; failed connections are not.

`/api/media` adds position and length, `/api/activity` adds 97 days of cached
GitHub levels, `/api/session` adds what the PC allows and its thread count, and
`/api/desktop` adds a friendly application name. Application names are merged
(for example `google-chrome` and `chrome`). A failed `accept` no longer ends
the service, and a late session check can no longer undo a fresh pairing.

Night light has no readable state in Noctalia, so its icon only confirms a tap.


## Android wrapper (1.0 release candidate)

One Kotlin Activity hosts the platform WebView; no native bridge, no bundled
browser, no native background service or new PC dependencies. The system
window handles immersive mode, landscape, cutouts and keep-awake. It permits
only the configured local HTTPS origin, refuses cleartext, blocks unrelated
navigation and file/content access, and cancels every TLS error. Android
validates the certificate chain and hostname against the system and explicitly
installed user CA stores; there is no certificate pinning or SSL override.
The browser cookie is still Secure/HttpOnly/SameSite and lives in WebView's
private cookie store. A new pairing replaces the previous single device.
Only the normalized origin is saved by the native app; never a pairing ticket.

The wrapper sends fixed lifecycle events to the existing frontend, which
closes metrics/spectrum sockets and disarms power confirmation in the
background. WebView timers are paused while the Activity is paused. Native
fullscreen/keep-awake replace the PWA browser APIs in this mode; the wrapper
does not register a service worker. The browser/PWA remains supported. The
Linux daemon is unchanged and must still be installed and running separately.

The test APK is minified, non-debuggable, separately identified and signed by a
disposable CI key; size is reported by the build. Actual Android WebView RAM,
battery/thermal behavior, local DNS and lifecycle/TLS behavior require device
testing. No public release until that validation and durable signing are set up.

RC2: eight-digit local pairing code (five guesses per five-minute ticket), renewable 400-day cookie and non-expiring server digest. An authenticated fixed APK endpoint reads at most 2 MiB only when requested. No update polling/daemon; the Android wrapper verifies package, signer and increasing version before handing off to the installer. No new backend dependencies. Actual phone rendering/RAM and real upgrade path remain device-gated.

RC3: root filesystem storage uses the existing statvfs telemetry rather than sampling another disk. Connection indicator follows existing WSS replies and reconnect state. Only the original compass arc rotates (60 seconds per revolution), and only on visible Home. Per-window close uses authenticated same-origin POST /api/window/close, existing rate limit, strict hexadecimal address validation and a fresh mapped-window lookup before a fixed Hyprland closewindow dispatcher; never kills a process. Annual contribution history is 365 cached values from the same bounded read, with null for absent days, and expanded DOM created on demand. No new dependencies, background polls or external GitHub calls.


RC4: managed service startup subscribes to Linux rtnetlink IPv4 address events
before comparing the currently selected address with the startup TLS address.
On notifications, the actual interface address is re-read with iproute2
(not the event payload); a changed address exits nonzero, releasing the state
lock so systemd can restart through the existing certificate preparation
script. The original CA, pairing state and update artifact are unchanged.
The existing same-subnet accept check and exact Host/Origin checks remain.
Normal systemd restart delay is 5 s; standard start-rate limiting still
applies during pathological rapid flapping. No additional service or periodic
address checks. A literal-IP origin changing is not equivalent to the old
origin; cookies are not migrated between origins. Prefer a stable resolvable
hostname. Android foreground connectivity callbacks and bounded failed-load
retries do not override TLS verification. Telemetry WSS has a client deadline
for connecting and for unanswered requests; server idle deadline is 15 s to
reclaim stale slots. Existing 2.5 s telemetry cadence and Music are unchanged.
The RC4 animation compatibility patch animates an ordinary HTML box containing
the static SVG arc and its diamond trail, using prefixed and unprefixed
transforms and a fixed compass-center origin. The snake/compass art remains
separate; the ring is animated only on visible Home and respects reduced motion.
No JS animation loop or backend changes. Physical WebView motion, Wi-Fi recovery
and real-device resource measurements remain release gates.

### First stable release

POP 1.0.0 retains the RC4 backend and native security model. The owner verified reconnection after Wi-Fi interruption, reboot persistence and rolling APK installation. On the tested router, both devices needed to be on the same Wi-Fi band. Cross-band connectivity and wider Android/router compatibility are not guaranteed; detailed physical resource benchmarks remain outstanding. The backend’s 0.5 protocol/version marker is retained for compatibility.
