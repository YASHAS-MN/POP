#!/usr/bin/env bash
# Owner-only, one-time provisioning. Never commit or send these files.
set -euo pipefail
umask 077
repo=YASHAS-MN/POP
dir="$HOME/.local/share/pop-android-signing"
command -v gh >/dev/null
command -v keytool >/dev/null
command -v openssl >/dev/null
gh auth status >/dev/null
mkdir -p "$dir"
chmod 700 "$dir"
key="$dir/pop.p12"
password="$dir/password"
if [[ ! -e $key && ! -e $password ]]; then
    existing=$(gh secret list -R "$repo")
    if grep -Eq '^POP_ANDROID_(KEYSTORE|KEY_PASSWORD)[[:space:]]' <<< "$existing"; then
        echo 'A signing identity already exists on GitHub. Recover the owner backup instead of replacing it.' >&2; exit 1
    fi
    openssl rand -hex 32 > "$password"
    keytool -genkeypair -storetype PKCS12 -keystore "$key" -storepass:file "$password" -keypass:file "$password" \
        -alias pop -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=POP Android"
fi
[[ -f $key && -f $password && ! -L $key && ! -L $password ]] || { echo 'Incomplete or unsafe key directory; recover from backup, do not create a replacement.' >&2; exit 1; }
chmod 600 "$key" "$password"
keytool -list -keystore "$key" -storepass:file "$password" -alias pop >/dev/null
base64 -w0 "$key" | gh secret set POP_ANDROID_KEYSTORE -R "$repo"
printf "%s" "$(<"$password")" | gh secret set POP_ANDROID_KEY_PASSWORD -R "$repo"
echo 'Owner signing secrets provisioned. Back up both local files securely; never share them.'
echo 'Re-run the Android workflow on the current branch to produce the rolling APK.'
