# POP maintenance instructions

- Product = POP (PC Over Phone). Landscape-only, LAN-native Android/browser sidecar for Hyprland. Separate GitHub repository from MAGELLAN.
- Primary metric = desktop memory PSS and idle CPU; reject general-purpose feature creep.
- Preserve existing working functionality. Keep PhoneBox in place until the user validates replacement.
- Never assume the AI runtime can write to `/home/magellan/Garage/prototypes/POP` directly. Supply a verified archive or run commands on the owner's machine.
- Development order: make a small change, local build, smoke test, benchmark, document caveats, then commit/push only when requested or clearly authorized.
- Security: never enable unauthenticated or plaintext remote system controls. No shell interpretation of client inputs, no root. Keep tokens private. Do not commit measurements that contain private hostnames/IPs.
- No background busy polling, no NVIDIA wakeup, no unnecessary network connections, no bundled native binaries.
- Primary backend Rust + single-thread Tokio + Axum (chosen by laptop benchmark); retain C baseline in Git history. Small static HTML/CSS/JS, fixed API paths, minimal libraries.
- Update README and docs/ARCHITECTURE.md with features and honest measurements whenever architecture changes.
