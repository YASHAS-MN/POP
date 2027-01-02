# POP v1.0.0 — Performance

A secure Rust LAN companion designed to minimize PC resource consumption. The original engineering target was a normal backend footprint below 5 MiB PSS.

## Stable release measurements

Measured on a physical laptop on 2027-01-02, using the published v1.0.0 Linux executable (SHA-256 verified).

| Workload | Mean PSS (MiB) | Mean RSS (MiB) | CPU (% of one logical CPU) | Peak backend threads | Context switches/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Idle, phone disconnected | 2.85 | 4.71 | 0.00 | 1 | 0.00 |
| Connected, Home | 3.01 | 4.87 | 0.15 | 1 | 6.52 |
| Expanded CPU/RAM monitoring | 3.21 | 5.19 | 1.52 | 2 | 9.03 |
| Music, spectrum off | 3.21 | 5.20 | 0.95 | 1 | 1.85 |

CPU includes backend and measured waited-child CPU (Music: 0.033% backend + 0.917% children). Memory and thread counts describe the backend only. Zero measured CPU is limited by sampling resolution, not a guarantee of zero work.

- **Local verified HTTPS:** 7.84 ms median, 8.89 ms maximum (10 requests; not phone RTT).
- **Linux executable:** 2,733,664 bytes (2.61 MiB).
- **Locally staged Android APK:** 66,902 bytes (65.33 KiB); package size, not Android runtime memory.

## Historical comparison

PhoneBoxAgent was previously observed at 134.85 MiB PSS. POP v1.0.0 on Home measured 3.01 MiB: approximately **97.77% lower observed PSS** (44.8 times smaller). These are historical observations under different workloads, not a controlled head-to-head comparison or a claim of feature parity.

## Why Rust?

The original pre-TLS C and Rust prototypes were measured on the same owner laptop on 2027-01-01:

| Prototype | Workload | PSS (MiB) | RSS (MiB) | CPU (% of one core) | Application protocol bytes/s |
| --- | --- | ---: | ---: | ---: | ---: |
| C | Idle | 0.162 | 2.062 | 0.000 | 0.00 |
| C | HTTP | 0.171 | 2.072 | 0.117 | 336.84 |
| Rust | Idle | 1.221 | 3.090 | 0.000 | 0.00 |
| Rust | HTTP | 1.291 | 3.158 | 0.133 | 351.78 |
| Rust | WebSocket idle | 1.363 | 3.230 | 0.000 | 0.00 |
| Rust | WebSocket active | 1.368 | 3.237 | 0.117 | 123.16 |

Two 30-second rounds per workload, 2.5-second request cadence, one thread in all cases. Rust HTTP cost 1.120 MiB additional PSS; WebSocket request-response reduced application protocol bytes by approximately 65% versus Rust HTTP. These small samples do not establish statistical significance or actual radio traffic savings. Rust was selected for memory safety and maintainability while remaining within the resource budget. The stable implementation adds TLS, persistent authentication, desktop controls and event-driven address monitoring.

## Reproduce

Environment: Linux Mint 27 (as reported by /etc/os-release), kernel 7.0.0-56-generic, AMD Ryzen 5 5600H (12 logical CPUs), 7.1 GiB usable RAM. Release commit: `2f57cfefd5ac263eab44b57ad4ba44e59487fbdf`. Installed executable SHA-256: `cb27c000c54581a090751963dd954b3decc4d26887edc395d4275d309b95e9ff`.

From the installed release checkout, close the phone app for idle, then open each relevant page for active measurements:

```sh
python3 tests/benchmark_service.py idle --seconds 60
python3 tests/benchmark_service.py active --seconds 60
python3 tests/benchmark_link.py --seconds 60
```

One 60-second run per stable workload, sampled approximately once per second using Linux /proc. PSS apportions shared memory; RSS includes resident shared pages. CPU is normalized to one logical CPU, not the entire machine. Existing Avahi and systemd-resolved services are excluded from backend figures; their PSS was unavailable and incremental overhead was not isolated. Context switches are not scheduler wakeups.

**Limitations:** TCP throughput was inconclusive because the socket set changed. CAVA spectrum was non-functional during stable-release testing and was excluded; Music functionality remains deferred. No Android runtime memory, energy, physical phone RTT or repeated-run variance was measured. No claim of independent security or performance validation.
