# POP v0.4 activity validation

Install optional packages only if needed: `sudo apt install playerctl cava`.
POP does not install or start either in the background. The existing systemd
service, CA and paired cookie are retained using the same host and state.
Enable the existing desktop controls locally. Power stays off unless enabled
separately. Pairing remains single-device by design.

## Local check
- Open the existing paired PWA, refresh, choose Activity.
- Play media in a MPRIS-enabled browser/player. Compare title, artist and status
  to `playerctl metadata`; try previous, pause/resume, next.
- Compare screen time to Noctalia's existing widget. POP does not estimate
  sleep/idle time outside what Noctalia records; top five app classes only.
- Compare streak to MAGELLAN's contribution cache. Until today's first
  contribution, yesterday's continuing streak is retained. Cache older than
  yesterday is marked stale; no GitHub requests or credentials used by POP.
- Tap Start spectrum while playing audio; check 16 bars respond, then close
  Activity or lock phone. `pgrep -af 'cava.*pop-v021/web/cava.conf'` should return
  nothing within seven seconds; pre-existing CAVA instances are not stopped.
- Disconnect Wi-Fi during spectrum, wait 10s, reconnect. Spectrum must require
  an explicit start again. Normal pairing should continue.
- All existing v0.3 features must remain intact.

## Resource benchmark
Run `python3 tests/benchmark_service.py idle --seconds 60` without phone
Activity; repeat `active --seconds 60` on Activity with spectrum OFF.
Then repeat with spectrum ON, using the same music/volume and power settings.
The script measures POP, existing discovery services and CAVA subprocesses.
PSS is preferred; RSS can double-count shared library pages, and context
switches are a proxy, not hardware wakeups. Do three rounds per condition.
Keep PhoneBox running identically in all measurements. Previous owner v0.3
POP mean PSS 2.69 MiB, idle 0% and active 0.033% one logical core; do not
interpret previous desktop load as a v0.4 speed guarantee.

CI uses fake playerctl/CAVA and temp Noctalia/GitHub fixture data. Neither
mock results nor CI host performance prove physical Android/laptop audio,
battery, or actual resource usage. CAVA pulse backend depends on the installed
audio server and its default output monitor. No raw audio is sent to the phone.
