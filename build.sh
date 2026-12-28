#!/usr/bin/env bash
# Builds the app from source: scripts/native.sh, then Gradle. The APK is not signed; `sign.sh` makes
# the one to publish. A copy signed with this computer's debug key is for trying it out only.
set -euo pipefail
cd "$(dirname "$0")"
[ ! -e ../env.sh ] || . ../env.sh	# where the toolchain, SDK, NDK, JDK and Gradle are on this computer
[ -e harper-sk/plugin ] || git submodule update --init
JOBS=${JOBS:-6} nice -n 15 scripts/native.sh
nice -n 10 gradle --console=plain -q assembleRelease
apk=build/outputs/apk/release/harper-android-release-unsigned.apk
tools=$ANDROID_HOME/build-tools/36.1.0
"$tools/zipalign" -c -P 16 4 "$apk" && echo "aligned"
key=${ANDROID_USER_HOME:-$HOME/.android}/debug.keystore
[ ! -e "$key" ] || "$tools/apksigner" sign --alignment-preserved true --v1-signing-enabled false --ks "$key" --ks-pass pass:android --in "$apk" --out build/harper-sk-debug-key.apk
sha256sum "$apk"
