# POP — PC Over Phone

**Lightweight, LAN-native companion for a Hyprland desktop. Landscape phone display only.**

POP is intentionally a separate repository from MAGELLAN. The goal is to replace the small subset of PhoneBox the owner uses, with the least possible desktop overhead. First milestone: **read-only telemetry + interactive landscape dashboard**. Nothing starts on boot, and PhoneBox remains installed.

## What works today (v0.1)

- Single Linux C executable, no third-party server/runtime dependencies; built with GCC and libc/libm.
- Static HTML/CSS/JS served to an existing Android browser. No installed phone app or server-side UI process.
- Landscape-only UI, four tabs (Overview, Vitals, Desktop, Activity), fullscreen option and minimal compass animation.
- Live CPU load and sensor temperature, memory, swap, AMD iGPU load, NVIDIA runtime suspend state (without invoking `nvidia-smi`), battery, AC, network throughput, disk throughput, storage and uptime. Unsupported sensors explicitly display `N/A`.
- CPU, network and disk counters are **sampled only when a connected phone requests telemetry**. Browser stops polling while hidden or on non-monitoring pages. 2.5-second visible refresh; zero periodic desktop polling when disconnected.
- Cryptographically random 256-bit per-process token (from `getrandom`), required in `X-POP-Token` for telemetry. The token is delivered as a URL fragment, not part of HTTP URL requests. It remains valid only while this server process runs.
- **No remote control endpoints.** Desktop, media, Shortcut Atlas, GitHub and screen-time modules are clearly labelled *planned*. The phone interface does not pretend they work.

## Install on the owner's Linux Mint / Hyprland PC

Use this as a stand-alone directory at:

```sh
/home/magellan/Garage/prototypes/POP
```

```sh
mkdir -p ~/Garage/prototypes
cd ~/Garage/prototypes
git clone https://github.com/YASHAS-MN/POP.git
cd POP
./build.sh
./build/pop --bind 0.0.0.0 --web ./web
```

**LAN is explicitly opt-in** (`--bind 0.0.0.0`). Without that option POP binds to `127.0.0.1` for isolated development. The default port is `8733`, change with `--port 8900` if needed. On your laptop find its LAN IP using `hostname -I` or `ip -4 addr`. On your landscape phone, connected to the same LAN, open:

```text
http://YOUR_LAPTOP_LAN_IP:8733/#TOKEN_FROM_TERMINAL
```

The server prints a 64-digit session token and the URL form to use. Never push tokens to GitHub. The phone stores the token only in the active tab's `sessionStorage`, and removes the URL fragment after reading it. Run `Ctrl+C` to stop the server. Nothing is added to Hyprland startup, systemd or MAGELLAN.

### Security limitation

**The v0.1 LAN connection is plain HTTP, not encrypted.** Anyone able to capture your LAN traffic may see its telemetry and bearer token. The random token prevents casual unauthenticated browsing but does not protect against network sniffing. Run only on a trusted isolated home LAN; do not forward port `8733`, expose it to the internet, or run it on a hostile/public Wi-Fi. POP explicitly refuses all state-changing HTTP requests. A later remote-control phase must first add authenticated TLS (or an authenticated encrypted transport); a plain HTTP token is not enough for shutdown or launching apps.

Phone-browser landscape enforcement is CSS-based (portrait mode shows a rotate prompt). The Fullscreen button requests an orientation lock when the browser supports it; browsers may reject that request. Rotate your phone physically and, if necessary, turn on Android auto-rotate.

## Resource engineering

**Hard constraints:** no background metric sampling, no Electron/Python/Node/.NET service, no GPU process, no NVIDIA GPU wakeups, no images/caches served from disk except 3 fixed static files, no audio capture until the media page is built. One accept loop, blocking while idle. Telemetry is calculated on demand and rate calculations use deltas between requests. Networking and filesystem information are read directly from `/proc` and `/sys`. The daemon does not need root.

The browser running on the phone consumes phone resources, *not desktop RAM*. `read-only` is a meaningful v0.1 product boundary: the selected remote-control features remain out of scope until transport security and command restrictions are implemented.

Measure **PSS** (proportional set size) before replacing PhoneBox:

```sh
pid=$(pgrep -n -x pop)
awk '/^Pss:/{print "POP PSS: " $2/1024 " MiB"}' "/proc/$pid/smaps_rollup"
pidstat -u -r -p "$pid" 1 30
```

Compare at idle with phone disconnected, idle while connected, and during active Vitals polling. Baseline from the owner's machine: PhoneBoxAgent roughly **134.85 MiB PSS / 150.19 MiB RSS**, sampled previously. POP's memory and CPU on that machine are **not verified yet**. Initial goals: below 15 MiB PSS and near-zero disconnected CPU.

## Design for future phases

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). Future functionality is limited to the chosen 21 features: clock/date, compass, uptime; CPU/RAM/GPU/battery/network/SSD; Hyprland workspaces, window switching, app launcher, Atlas and desktop; lock, night light and guarded power actions; MPRIS media, on-demand CAVA spectrum, screen time and GitHub streak. **Cinnamon is explicitly unsupported.**

## Build and test

```sh
./build.sh
./tests/smoke.sh
```

Only standard Linux/GCC development tools are required. No build step on the phone. `tests/smoke.sh` checks localhost auth, token requirements, read-only route policy, static resources and valid telemetry JSON. It does not emulate the owner's hardware or Android browser.

## Uninstall / rollback

Terminate POP with `Ctrl+C`. Delete the extracted directory and its `build/` output if no longer needed; no system files were changed. Keep PhoneBox until you personally verify feature parity. POP v0.1 makes **no changes** to the MAGELLAN repository, Noctalia, Hyprland configuration or login/boot assets.