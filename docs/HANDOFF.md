# POP v0.5 handoff

Written 1 January 2027 for the next developer or AI assistant. Read
[AGENTS.md](../AGENTS.md) first: its rules apply to everything below.

## What POP is

POP (PC Over Phone) turns an Android phone in landscape into an always-on
side screen for a Hyprland laptop, over the local network. Rust backend
(single-thread Tokio, Axum, Rustls), plain HTML/CSS/JS in `web/`, no framework.
It replaces PhoneBox, which must keep running until the owner says otherwise.

## Where things stand

- Branch `pop-v0.5`, built on `pop-v0.4`. Not merged into `main`.
- The five-page interface and its backend are built and tested on a private
  copy with sample data.
- **Not installed.** The live service still runs v0.4.
- **Not tried on a real phone.** No real restart has been performed.

## Design the owner has locked

Do not change these without asking.

- Pure black background, purple and neon purple, minimal. Landscape only.
- Logo: a compass with a king cobra coiled on the vertical needle. Always on
  the left of Home, slightly animated, for show only. Never a control.
- Five pages, changed by swiping:
  1. **Home:** logo, time, date, four resource bars (battery included), screen
     time total, temperature, network speed, lock and restart.
  2. **Workspaces:** 1-10, open applications, quick launch.
  3. **Today:** screen time by application, GitHub streak and activity map.
  4. **Performance:** CPU and RAM side by side; tapping one opens it in place
     with a bar per application.
  5. **Music:** player in the centre; it slides left when timed lyrics exist.
- No volume or brightness controls. No extra pages.
- The app icon is the owner's star mark (`web/icon-*.png`).

## Code map

| File | Role |
| --- | --- |
| `backend/src/main.rs` | Routes, security checks, rate limits |
| `backend/src/usage.rs` | CPU and memory by application, from `/proc` |
| `backend/src/lyrics.rs` | LRCLIB lookup through `curl`, timing parser |
| `backend/src/activity.rs` | Player, screen time, GitHub cache, spectrum |
| `backend/src/names.rs` | Friendly application names |
| `backend/src/hypr.rs`, `power.rs` | Hyprland commands, confirmed power actions |
| `web/app.js` | One timer; only the open page asks the PC for data |
| `web/logo.svg`, `web/halo.png` | Still logo and its glow; moving parts are inline in `index.html` |

More detail: [ARCHITECTURE.md](ARCHITECTURE.md), last section.

## Build and test

```sh
bash build.sh
cargo test --manifest-path backend/Cargo.toml --locked
for t in v02 v021 v03 v04 v05; do python3 tests/$t.py; done
python3 tests/ui.py            # needs google-chrome and Node 22+
```

Last results: 14 unit tests, 5 end-to-end suites and 24 interface checks
passed. Idle memory (PSS) was 2.78 MiB against 2.56 MiB for v0.4, measured the
same way. Idle CPU was 0%. With RAM open by application, CPU was about 3% of
one core.

Never test a real restart. `tests/ui.py` fakes those replies on purpose.

## Next steps

1. Get the owner's yes, then install. `scripts/service.sh install` refuses to
   overwrite, so back up the installed folder and uninstall first. Pairing is
   kept by design.
2. Restart needs `bash scripts/service.sh controls power`. That also permits
   suspend and shutdown through the API, so it needs the owner's yes too.
3. Check on the phone: text weight (Roboto there, Inter in the screenshots),
   swiping, full screen, wake lock, battery use of the animation, and lyrics
   with a real player.
4. Add `python3 tests/v05.py` after the `v04.py` line in
   `.github/workflows/pop.yml`. The login used for this push could not edit
   workflow files, so CI does not run that suite yet.
5. The owner said they want changes to the PC details and will explain later.
   Ask; do not guess.

## Known limits

- Window titles are deliberately not sent to the phone, only application names.
- Noctalia does not report night light state, so that icon only confirms a tap.
- The GitHub map reads the cache written by the MAGELLAN dial. If the dial is
  not running, the map stops updating.
- Lyrics send the song title and artist to lrclib.net, once per song, only
  while the music page is open.
- One paired phone at a time.

## Working with the owner

Show a picture before building anything visual. Change only what was asked.
Keep messages short. When something is clearly broken, fix it rather than
listing it.
