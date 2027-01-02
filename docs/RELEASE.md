# POP 1.0.0 — Installation guide

POP turns an Android phone into a local monitoring and control panel for a Linux PC running Hyprland. Install the Linux service first, then the Android app, establish certificate trust and pair the devices.

[Download the stable release](https://github.com/YASHAS-MN/POP/releases/tag/v1.0.0)

## 1. Requirements

| Component | Requirement |
| --- | --- |
| PC | Linux x86_64 with compatible glibc and systemd user services |
| Desktop | Hyprland for desktop controls |
| Phone | Android 8 or newer, with System WebView |
| Network | Both devices on the same trusted LAN |
| Tools | Git, curl, tar, OpenSSL, qrencode, iproute2, Python 3; Avahi or an existing LAN DNS hostname |

No compiler, GitHub account, MAGELLAN installation or root service is required. Windows and macOS are not supported. Some optional dashboard features depend on local integrations.

## 2. Install the Linux service

Run these commands from a terminal in your Hyprland session, as your normal desktop user.

On Debian, Ubuntu or Linux Mint, install the dependencies:

```sh
sudo apt install git curl tar openssl qrencode iproute2 python3 avahi-daemon
```

On other distributions, install the equivalent packages using your package manager. For optional media controls and spectrum visualization, install playerctl and CAVA.

Download the matching source checkout and published prebuilt binary:

```sh
git clone --branch v1.0.0 --depth 1 https://github.com/YASHAS-MN/POP.git ~/POP
cd ~/POP
tmp=$(mktemp -d)
base=https://github.com/YASHAS-MN/POP/releases/download/v1.0.0
curl -fL "$base/POP-linux-x86_64.tar.gz" -o "$tmp/POP-linux-x86_64.tar.gz" &&
curl -fL "$base/SHA256SUMS" -o "$tmp/SHA256SUMS" &&
(cd "$tmp" && grep '  POP-linux-x86_64.tar.gz$' SHA256SUMS | sha256sum -c -) &&
mkdir "$tmp/linux" &&
tar -xzf "$tmp/POP-linux-x86_64.tar.gz" -C "$tmp/linux" &&
bash build.sh --ci --from-dir "$tmp/linux"
```

Continue only after the script reports a verified CI binary. It checks the bundle's commit, binary checksum and glibc compatibility. Nothing is compiled. Obtain the files from the official release; checksums alone do not authenticate a publisher.

Identify the network interface connected to your phone's LAN:

```sh
ip -br -4 addr
```

For example, if your Wi-Fi interface is wlo1, run:

```sh
bash scripts/service.sh install wlo1
bash scripts/service.sh doctor
```

Replace wlo1 with your actual interface. Do not select loopback. If Avahi is unavailable, provide an existing resolvable LAN hostname as the second install argument (for example, pc.local, if that is your actual hostname).

The installer enables a systemd user service and generates local TLS credentials. Check that the service is active and that the hostname and IP TLS health checks succeed before continuing. The installer does not change firewall rules.

## 3. Install the Android app

Download [POP-1.0.0.apk](https://github.com/YASHAS-MN/POP/releases/download/v1.0.0/POP-1.0.0.apk) and [SHA256SUMS](https://github.com/YASHAS-MN/POP/releases/download/v1.0.0/SHA256SUMS) from the official release. If downloaded to the PC in the same directory, verify the APK before transferring it:

```sh
grep '  POP-1.0.0.apk$' SHA256SUMS | sha256sum -c -
```

Open the verified APK on Android and approve installation. Android may require temporary permission for the browser or file manager to install unknown apps. No developer tools or Android SDK are needed.

## 4. Establish certificate trust

Each PC generates its own local certificate authority (CA). With the default state directory, its public certificate is:

```text
~/.local/state/pop/tls/ca.crt
```

If you configured XDG_STATE_HOME or POP_STATE_DIR, use the corresponding state directory instead.

Display the certificate fingerprint:

```sh
openssl x509 -in ~/.local/state/pop/tls/ca.crt -noout -fingerprint -sha256
```

Transfer only ca.crt to your phone over a trusted path such as USB. Verify its fingerprint against the PC's certificate. In Android Settings, find Security > Encryption and credentials > Install a certificate > CA certificate (names vary by manufacturer).

Installing a user CA extends Android's certificate trust. Accept this only for your own trusted PC. Never transfer the CA private key or server private key. Remove the user CA when you no longer use POP. Do not bypass TLS warnings.

## 5. Pair the phone

Connect both devices to the same trusted local network. On the tested router, both needed to use the same Wi-Fi band (2.4 GHz or 5 GHz); cross-band connectivity depends on router configuration.

On the PC:

```sh
cd ~/POP
bash scripts/service.sh pair
```

The terminal displays a server address and an eight-digit one-time pairing code. Open POP on Android, enter that address and submit the code on the pairing screen. Alternatively, paste the full private pairing URL into the connection sheet.

If the hostname does not resolve on Android, generate a verified IP-based pairing instead:

```sh
bash scripts/service.sh pair --ip
```

Use the newly displayed address and code. Each ticket expires after five minutes and allows five attempts. Keep tickets private.

POP remembers the authenticated session across ordinary restarts and compatible APK updates. Only one paired client is supported; pairing another browser or phone replaces the previous session. A changed literal IP address may require pairing the new origin. Prefer a working stable hostname.

## 6. Enable controls (optional)

Monitoring is available by default. The PC owner explicitly chooses whether to allow control actions.

| Mode | Command |
| --- | --- |
| Monitoring only | `bash scripts/service.sh controls off` |
| Desktop controls | `bash scripts/service.sh controls desktop` |
| Desktop and confirmed power controls | `bash scripts/service.sh controls power` |

Enable power controls only if you want the paired phone to be able to shut down or reboot the PC. Save your work before testing these actions.

## 7. Using POP

Swipe horizontally between the five landscape pages.

| Page | Function |
| --- | --- |
| Home | Clock, system telemetry, connection status and enabled lock/power controls |
| Workspaces | Hyprland workspaces, open windows and fixed application launchers |
| Today | Screen time and GitHub contribution history when compatible local data exists |
| Performance | CPU and RAM usage, including expandable application breakdowns |
| Music | Compatible media player controls, optional spectrum and available synchronized lyrics |

Press Android Back to open the connection sheet (or dismiss an open power menu). Use Exit POP to close the app.

Core communication stays on the local network over authenticated HTTPS and WebSockets. Lyrics retrieval sends current song metadata to LRCLIB over the internet. Screen-time and GitHub history depend on compatible Noctalia and MAGELLAN data; they are not required for core monitoring. Music behavior and broader hardware compatibility may vary.

## 8. Service management

Run these commands from ~/POP on the PC.

| Action | Command |
| --- | --- |
| Status | `bash scripts/service.sh status` |
| Start / stop / restart | `bash scripts/service.sh start` / `stop` / `restart` (same script) |
| Diagnose | `bash scripts/service.sh doctor` |
| Refresh TLS leaf | `bash scripts/service.sh refresh` |
| Revoke access | `bash scripts/service.sh revoke` |
| Uninstall service | `bash scripts/service.sh uninstall` |

Uninstall preserves the local CA and pairing state. For permanent removal, revoke access before uninstalling, remove the retained POP state only if you no longer need it, uninstall the Android app and remove its POP user CA.

## 9. Updates and RC4 migration

Use matching stable release instructions and verified Linux bundles for future updates. Preserve the existing CA and state directory. For RC4, obtain the stable checkout and verified binary as above, uninstall only the service, reinstall with the existing interface, hostname and state directory, and restore the previous control mode.

Install the newer official signed APK over the existing permanent-channel app without clearing its data. Version 1.0.0 uses versionCode 5 and the same signing identity as the permanent RC4 channel. Disposable test APKs are not the permanent channel.

The maintainer's authenticated LAN staging workflow remains available for matching CI artifacts; ordinary users can download stable signed APKs directly without GitHub login or signing keys. See [Android setup and security](ANDROID.md).

## 10. Troubleshooting

| Symptom | Action |
| --- | --- |
| Service fails to start | Check status, dependencies, selected interface and port 8733 |
| Hostname not found | Try `bash scripts/service.sh pair --ip` |
| TLS rejected | Run doctor, verify the correct CA and server address; never bypass TLS |
| Pairing expired | Generate a new ticket |
| Devices cannot connect | Check LAN isolation, Wi-Fi bands and firewall rules |
| IP changed | Run doctor; update the phone address and pair the new origin if needed |
| Controls unavailable | Check the selected control mode and Hyprland session |
| Compass stationary | Check reduced-motion settings; Android Animator duration scale 1x enables motion when desired |
| Music unavailable | Check playerctl, compatible player and optional CAVA |

If the firewall blocks POP, permit TCP port 8733 only from your trusted local subnet using your distribution's firewall tools. Never disable the firewall or forward the port to the internet.

For additional details, see [Android setup and security](ANDROID.md) and [the repository README](../README.md). Report reproducible problems through [GitHub Issues](https://github.com/YASHAS-MN/POP/issues), without sharing pairing tickets, cookies or private keys.
