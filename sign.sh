#!/bin/bash
# Signs the APK `build.sh` made with the release key; what comes out may be published.
#   ./sign.sh <file.p12> <out.apk> [slovak|neutral]
# with the alias and the password of the key in HARPER_KEY_ALIAS and HARPER_KEY_PASSWORD. Let a password
# manager set them, never write them on the command line.
# The debug key `build.sh` uses is for trying the app out, never to be published, because Android
# would not accept an update signed with another key.
set -eu
: "${HARPER_KEY_ALIAS:?the alias of the key}" "${HARPER_KEY_PASSWORD:?the password of the key}"
key=${1:?the key file}; out=${2:?where to write the signed APK}; flavour=${3:-slovak}
[ ! -e "$out" ] || { echo "$out exists already" >&2; exit 1; }
cd "$(dirname "$0")"
[ ! -e ../env.sh ] || . ../env.sh	# as in build.sh
tools=$ANDROID_HOME/build-tools/36.1.0
# Only the signature may be added, nothing moved or put inside, or it does not fit the APK somebody
# else builds from the same source. The old v1 signature is for Android 6 and older.
"$tools/apksigner" sign --alignment-preserved true --v1-signing-enabled false --ks "$key" --ks-type PKCS12 --ks-key-alias "$HARPER_KEY_ALIAS" \
	--ks-pass env:HARPER_KEY_PASSWORD --key-pass env:HARPER_KEY_PASSWORD \
	--in "build/outputs/apk/$flavour/release/harper-android-$flavour-release-unsigned.apk" --out "$out"
"$tools/zipalign" -c -P 16 4 "$out"
"$tools/apksigner" verify --print-certs "$out" | head -2
sha256sum "$out"
