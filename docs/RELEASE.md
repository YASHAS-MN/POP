# Install POP 1.0.0

Requirements: Linux x86_64, compatible glibc (the bundle records its minimum),
Hyprland for desktop controls, Android 8+ with System WebView, one trusted local
network, and the usual Linux tools (git, curl, tar, openssl, qrencode, iproute2,
Python 3, systemd user service). No root service or compiler required. If IP
discovery fails, check the router and use a private IPv4; never bypass TLS.
On the tested router, use the same 2.4 GHz or 5 GHz Wi-Fi band on both devices.

## First installation

From a terminal in your Hyprland session:

```sh
git clone --branch v1.0.0 --depth 1 https://github.com/YASHAS-MN/POP.git ~/POP
cd ~/POP
tmp=$(mktemp -d)
base=https://github.com/YASHAS-MN/POP/releases/download/v1.0.0
curl -fL "$base/POP-linux-x86_64.tar.gz" -o "$tmp/POP-linux-x86_64.tar.gz"
curl -fL "$base/SHA256SUMS" -o "$tmp/SHA256SUMS"
(cd "$tmp" && grep '  POP-linux-x86_64.tar.gz$' SHA256SUMS | sha256sum -c -) &&
mkdir "$tmp/linux" &&
tar -xzf "$tmp/POP-linux-x86_64.tar.gz" -C "$tmp/linux" &&
bash build.sh --ci --from-dir "$tmp/linux"
```

Continue only if the last command prints a verified CI binary. This checks the
bundle's commit, binary checksum and glibc compatibility. Download only from
the trusted release page; a checksum alone does not authenticate its publisher.

Find your Wi-Fi interface with `ip -br -4 addr`; for example, replace
`wlo1` below with the interface actually used by your PC:

```sh
bash scripts/service.sh install wlo1
bash scripts/service.sh doctor
```

If Avahi is unavailable, supply an existing resolvable LAN hostname as the
second argument to install. The local CA and session state are outside the repo.
Download **POP-1.0.0.apk** from the release page and check its SHA-256 against
SHA256SUMS. Transfer only the public CA certificate
`~/.local/state/pop/tls/ca.crt` over a trusted path, verify the fingerprint,
install it as a user CA, and follow [Android setup](ANDROID.md). Use the
locally generated pairing code (`bash scripts/service.sh pair` or `pair --ip`).
One paired origin/client at a time. Controls are off by default;
`bash scripts/service.sh controls desktop` enables fixed desktop actions,
and `controls power` explicitly enables confirmed power actions.

## Upgrade from RC4

Keep the existing Android package and POP state. Obtain the stable checkout
and verified Linux binary as above, then uninstall only the service and
reinstall using your existing interface, hostname and state directory. Restore
the control mode you previously chose. Never delete the state or CA.
The signed release APK uses the existing package ID and versionCode 5, so an
RC4 permanent-channel APK can be upgraded in place. The owner's existing
authenticated LAN staging script remains available for matching CI artifacts;
ordinary users can download the stable signed APK directly without GitHub login.
