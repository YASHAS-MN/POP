# POP Android 1.0.0

This is a minimal Android 8+ wrapper for the current POP PC interface.
The Linux service is still required. Android uses its installed system WebView.
No app background service, camera, storage, notification or location permission. RC2 adds the Android user-approved install permission for rolling updates.

## Install and pair

1. On the PC, install the tested prebuilt binary for this branch using the
   existing [prebuilt instructions](PREBUILT.md). Preserve the POP state folder
   and CA. Use the same LAN interface and hostname.
2. Download the signed POP APK from the [stable release](https://github.com/YASHAS-MN/POP/releases/tag/v1.0.0) and verify its SHA-256 checksum.
   Transfer and open it on your Android device. Android may require temporary
   permission for your chosen file manager to install unknown apps.
3. Both devices must be on the same trusted LAN. POP uses **HTTPS only**.
   If your POP CA is already installed on Android, reuse it. Otherwise copy
   only the public `~/.local/state/pop/tls/ca.crt` over a trusted path, verify
   its fingerprint locally with
   `openssl x509 -in ~/.local/state/pop/tls/ca.crt -noout -fingerprint -sha256`,
   and explicitly install it as a CA certificate in Android Settings.
   Do not transfer the private CA key or server key.
4. Open POP, enter the server address (for example `https://pc.local:8733/`).
   Accepted origins are private/link-local IPv4 or .local/.lan/.home.arpa DNS
   names, port 8733 by default. Alternative local ports >=1024 are accepted.
   If the hostname does not resolve on Android, use the verified IP fallback
   from `bash scripts/service.sh pair --ip`. Do not ignore TLS errors.
5. Run `bash scripts/service.sh pair` on the PC for a fresh one-time ticket.
   Paste the full pairing URL into the native connection sheet, or paste just
   the ticket into the existing POP pairing screen. Do not share the ticket.
   Pairing in WebView replaces the previous paired browser/device; a successful
   pairing stays in WebView's cookie store until revoked or expired.
6. Android Back dismisses an open power menu; otherwise it opens the connection
   sheet. Exit POP is available there. Switch to another PC only by explicitly
   entering its new local origin. Transient system bars may still appear on an
   edge swipe or when the keyboard/system UI is active.

TLS trust follows Android's system and explicitly installed user CA stores.
The app does not implement certificate pinning; a CA trusted by Android can
authenticate a matching allowed hostname. The wrapper rejects all SSL errors;
the server separately verifies Host/Origin and accepts only authenticated
requests. Use a trusted LAN and remove the POP user CA when no longer needed.

## RC1 test package and build (historical)

The CI artifact is a non-debuggable APK with separate package ID
`io.github.yashasmn.pop.test`, signed with a **disposable** CI key generated
for each build. This is installable for physical validation, not a stable
release. A subsequent test build normally requires uninstalling the prior
test APK and pairing again. The permanent release ID is `io.github.yashasmn.pop`;
set up an owner-controlled durable signing key before publishing it.
No private signing key is committed or uploaded.

Build only on CI or a development machine with JDK 17, Gradle 8.9,
Android SDK 35 and build-tools 35.0.0. Gradle uses the existing POP launcher
icon. The only test dependency is JUnit; R8 removes unused Kotlin code.
APK size is recorded by CI rather than assumed. No Android SDK/Cargo
installation or compilation is required on the owner's laptop.

## Release-candidate audit and device gate

- Server: LAN interface/subnet guard; bounded TLS/HTTP/WS, strict origin,
  one-use pairing, hashed session persistence, opt-in fixed desktop commands,
  action- and session-bound, expiring, consumed-on-confirm power challenges.
- Wrapper: same-origin navigation, restricted addresses, no file/content
  access, no Javascript bridge or debug WebView, no cleartext/TLS bypass.
- Frontend: existing five pages and adaptive layout, no extra polling; native
  background events stop metrics and spectrum and cancel power confirmation.
  A stalled JS timer cannot extend the confirmation window.
- CI: Rust/C tests, browser and isolated JS regressions, Linux artifact
  packaging; Android parser unit tests, lint, minified APK and signature
  verification. This is not a formal penetration test.

Physical validation required: correct CA accepted and wrong/untrusted CA
rejected; initial pairing and relaunch persistence; both landscape directions
and edge/cutout; status/navigation bar recovery after switching apps; Wi-Fi
loss/reconnect; PC offline/retry; no ongoing requests while app backgrounded;
all five pages and lock/music/workspaces; then owner-only actual shutdown
and reboot after saving work. Keep an eye on Android battery/RAM/thermal and
Linux idle PSS/CPU. Owner verified Wi-Fi reconnection, reboot persistence and in-place rolling APK updates before the first release. Broader device compatibility, battery and thermal measurements remain subject to physical testing. On the tested router, use the same Wi-Fi band on both devices.

## RC2 rolling channel

The permanently signed channel uses package `io.github.yashasmn.pop`. In
contrast, the disposable CI test channel uses `io.github.yashasmn.pop.test`
and cannot update the previous RC1 test APK in place. Install the permanent
channel once, pair again once, then future APK updates retain WebView data.
For the first installation without moving a file manually, stage the owner-signed
APK below, pair in your phone browser at the same HTTPS origin using the code,
then open `/api/android/update` on that origin and approve installation.
Pair the permanent app afterward (which replaces the browser session).
Run `bash scripts/android-signing.sh` once as the repository owner (requires
GitHub CLI authenticated with repository secret permission, keytool and
OpenSSL). It generates the owner-controlled key locally, stores only encrypted
GitHub Actions secrets remotely, and never prints the password. Back up the
local private key and password offline. Do not overwrite or rotate casually.
Never expose the key to PR builds. Re-run Android CI after provisioning.

After each successful permanent-channel Android build, on the PC with the
matching clean checkout and installed POP service, run
`bash scripts/android-update.sh`. This verifies the exact CI artifact's
commit and checksum before atomically staging a private APK in POP state.
The phone's Back menu has **Check for updates**. It downloads only on request
over the configured HTTPS origin with the existing authenticated cookie,
limits the APK to 2 MiB, checks the package, signer and increasing version
code, and launches the Android installer only after user approval. Android
may require enabling installation from POP once. No update service, polling,
GitHub login on the phone, or new server listener. Increment versionCode for
each new native update. GUI-only changes still need no APK update.

Pairing now supports an 8-digit one-time code shown by `service.sh pair`
or `pair --ip`, five attempts per ticket, five-minute expiry. Full QR links
still work. Session hashes no longer expire on the server; previously valid
sessions migrate on a successful session check. Cookies renew on session
checks with a 400-day maximum age (browser-managed expiry); if the device is
unused for longer or app data is cleared, pair again. A different origin has
a different cookie. Explicitly revoke with `bash scripts/service.sh revoke`.
One paired client at a time; successful re-pairing replaces the previous one.

