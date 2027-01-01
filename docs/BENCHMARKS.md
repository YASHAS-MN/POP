# Backend decision — 2027-01-01

Owner laptop, 12 logical CPUs; two 30-second rounds per workload; 2.5-second request cadence. Directly measured pre-TLS C/Rust v0.1 prototypes, not v0.2. Mean of per-round values (two samples, also median). No private host/IP data copied.

| Variant | Mode | PSS MiB | RSS MiB | CPU/one core % | bytes/s (application protocol) | Threads |
|---|---|---:|---:|---:|---:|---:|
| c | idle | 0.162 | 2.062 | 0.000 | 0.00 | 1 |
| c | http | 0.171 | 2.072 | 0.117 | 336.84 | 1 |
| rust | idle | 1.221 | 3.090 | 0.000 | 0.00 | 1 |
| rust | http | 1.291 | 3.158 | 0.133 | 351.78 | 1 |
| rust | ws_idle | 1.363 | 3.230 | 0.000 | 0.00 | 1 |
| rust | ws | 1.368 | 3.237 | 0.117 | 123.16 | 1 |

Decision: Rust is primary. HTTP PSS delta 1.120 MiB, CPU delta ~0.017 percentage point one core; WS PSS overhead ~0.077 MiB and protocol bytes reduced ~65% vs Rust HTTP. Both run one thread. Tiny sample and tick resolution prevent strong statistical claims. WS measured request-response, not push. TLS, actual radio traffic/power, scheduler wakeups and dGPU status not measured. No claim of complete PhoneBox replacement.

v0.2 target: normal PSS <=5 MiB where feasible; <=10 MiB budget. Run tests/benchmark_v02.py with 60s rounds and repeat with real phone disconnected/active. Compare PSS, CPU and contextual system power conditions. No scheduler wakeups inferred from context switches.
