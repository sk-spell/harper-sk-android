#!/usr/bin/env bash
# Puts what native.sh built, and the licences of it, where Gradle packs them from: what both apps have
# into src/main, the Slovak module and its licences into src/slovak. Usage: assets.sh slovak|neutral
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
cd "$(dirname "$0")/.."
common=src/main/assets/licenses slovak=src/slovak/assets
rm -rf src/main/assets "$slovak"
mkdir -p "$common" src/main/jniLibs/arm64-v8a
cp native/target/aarch64-linux-android/release/libharper_android.so src/main/jniLibs/arm64-v8a/
( cd native; ../scripts/third-party-licenses.py ) > "$common/THIRD-PARTY-LICENSES"
cp licenses/NOTICE "$common/NOTICE"
cp licenses/LICENSE-APACHE-2.0 "$common/"
if [ "$1" = slovak ]; then
	mkdir -p "$slovak/licenses"
	cp harper-sk/plugin/target/wasm32-unknown-unknown/release/harper_sk.wasm "$slovak/harper-sk.wasm"
	sed "s/@@SK_COMMIT@@/$(git -C harper-sk rev-parse HEAD)/" licenses/NOTICE-slovak > "$slovak/licenses/NOTICE-SLOVAK"
	for l in MPL-2.0 CC-BY-SA-4.0; do cp "harper-sk/LICENSE-$l" "$slovak/licenses/"; done
fi
