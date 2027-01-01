# POP engineering notes

## Fixed product constraints

- Product: **POP — PC Over Phone**; separate repository `YASHAS-MN/POP` and local workspace `/home/magellan/Garage/prototypes/POP`.
- Hyprland is the only intended desktop; Android phone accesses dashboard on local LAN; landscape only.
- Resource reduction compared with PhoneBox is priority number one, not breadth or polish.
- Never modify MAGELLAN install, Hyprland session, PhoneBox state, or system boot in v0.1.
- No service/autostart until the user tests idle, Wi-Fi disconnect and reconnect.

## Process split

```text
Android browser (renders compass + panels, owns animation)
         │ HTTPS + authenticated control plane (future)
         │ HTTP + bearer token, read-only (v0.1, trusted LAN only)
         ▼
Single POSIX C process "pop" (blocking accept, no timer)
         ├── local read-only procfs/sysfs telemetry
         ├── Hyprland .socket2 events (future, only when connected)
         ├── MPRIS / CAVA on demand (future)
         └── existing MAGELLAN screen-time and GitHub cache (future)
```

Server static routing is intentionally fixed (not a general filesystem server). Network requests do not trigger shell commands. No HTTP mutations are registered, and any POST/PUT/etc returns 405.

## User-selected feature modules

| Module | Scope | Current status |
|---|---|---|
| Ambient | Clock, date, animated design compass, uptime | Ready |
| Hardware | CPU / temp; RAM / swap; AMD load; NVIDIA runtime sleep; battery / charging; LAN speed; SSD usage and activity | Ready with host-specific sensor detection limits |
| Desktop | Live workspaces, window switching, app launch allowlist, Shortcut Atlas, show desktop | Planned: requires secure encrypted control |
| Controls | Lock, night light, suspend, restart, shutdown | Planned: requires secure encrypted control and confirmations |
| Media | MPRIS playback and on-demand spectrum | Planned |
| Productivity | Screen-time and GitHub streak | Planned |

No audio visualizer and no GitHub network fetch run in the server now. Future visualizer should connect to the existing CAVA source only when the media page is visible, stop immediately otherwise, and compare before/after idle PSS.

## Security acceptance criteria for remote control

1. Authenticated encrypted LAN transport: HTTPS with device trust, or equivalent. No remote control over plain HTTP.
2. Persistent phone pairing with random credential in a user-only (mode 0600) data directory; explicit revoke/disconnect.
3. Prevent cross-site requests and require origin and CSRF defence even on the LAN.
4. Explicit allowlist for quick launch (`argv` exec, never shell); validate workspace IDs.
5. Confirm sensitive actions (sleep/reboot/shutdown) on the phone before sending; prevent duplicate actions and rate-limit.
6. No arbitrary command execution, no root privileges, no internet port forwarding. Test on a trusted LAN only.

## Resource acceptance criteria

- Measure PSS and one-core CPU, not just RSS. Idle disconnected ideally near 0% CPU; active metrics expected nonzero.
- Server must not wake sleeping NVIDIA discrete GPU. Read PCI sysfs `runtime_status`, never `nvidia-smi`.
- Poll only views that need fresh data. Minimize reads and page activity on inactive/hidden phone tabs.
- Benchmark repeated paired 60-second samples: PhoneBox alone, POP disconnected, POP overview, POP Vitals, POP media when ready. Do not claim savings from one sample.
- Target PSS under 15 MiB; any breach is a reason to reconsider implementation or feature.

## Known limitations / planned corrections

- v0.1 does not yet provide end-to-end encryption and is telemetry-only. Authorization token is not a defence against passive network interception.
- Default route interface and disk selection are heuristic; disconnected interfaces, unusual filesystem layouts, system without BAT0, multi-battery and non-AMD graphics will report missing/partial values. Disk activity is whole drive, not specifically root filesystem.
- Battery AC lookup currently handles AC or ACAD names; some machines use another name. This does not affect capacity readings.
- Orientation locking APIs often require fullscreen and HTTPS; CSS gating always works, browser may decline physical rotation lock.
- No tests on an actual Hyprland laptop or an Android phone yet. Do not claim real-device validation.
