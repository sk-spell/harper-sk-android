#!/usr/bin/env bash
# Builds what Gradle does not: the Slovak module from the harper-sk submodule, the Rust library and
# the licence texts, and puts them where Gradle packs them from. Everything comes from source.
#
# Needs cargo of the version in scripts/rust-version with the targets aarch64-linux-android and
# wasm32-unknown-unknown, and ANDROID_NDK_HOME. The same sources give the same files wherever they
# are built: paths of this computer are replaced and the linker writes no build id.
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
want=$(cat scripts/rust-version)
have=$(rustc --version | cut -d' ' -f2)
[ "$have" = "$want" ] || { echo "rustc $want is needed, this is $have" >&2; exit 1; }
: "${ANDROID_NDK_HOME:?the NDK}"
cargo_home=${CARGO_HOME:-$HOME/.cargo}
jobs=${JOBS:-$(nproc)}
remap="'--remap-path-prefix=$cargo_home=/cargo', '--remap-path-prefix=$root=/harper-android'"

# Two macros of Harper's dependencies write something else in every build: `blanket` the order of what
# it generates (patches/blanket/CHANGES-HERE) and `const-random` a random number, unless it is given a seed.
export CONST_RANDOM_SEED=harper-android
blanket() { # the copy has to be inside the workspace that uses it, a path outside gets into symbol names
	mkdir -p "$1/target/patches"
	rm -rf "$1/target/patches/blanket"
	cp -rp patches/blanket "$1/target/patches/"
	echo "paths=['$root/$1/target/patches/blanket']"
}
sk_paths=$(blanket harper-sk/plugin)
native_paths=$(blanket native)

# The dictionary is expanded once here, not on the phone.
(
	cd harper-sk/plugin
	cargo run --locked --release -j "$jobs" --example bake_pack
	cargo build --locked --release -j "$jobs" --target wasm32-unknown-unknown \
		--config "$sk_paths" --config "target.wasm32-unknown-unknown.rustflags=[$remap]"
)

bin=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin
export CC_aarch64_linux_android=$bin/aarch64-linux-android26-clang AR_aarch64_linux_android=$bin/llvm-ar
export CFLAGS_aarch64_linux_android="-ffile-prefix-map=$cargo_home=/cargo -ffile-prefix-map=$root=/harper-android"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
(
	cd native
	cargo build --locked --release --lib -j "$jobs" --target aarch64-linux-android \
		--config "$native_paths" --config "target.aarch64-linux-android.rustflags=[$remap, '-Clink-arg=-Wl,--build-id=none']"
)

assets=src/main/assets
mkdir -p "$assets/licenses" src/main/jniLibs/arm64-v8a
cp native/target/aarch64-linux-android/release/libharper_android.so src/main/jniLibs/arm64-v8a/
cp harper-sk/plugin/target/wasm32-unknown-unknown/release/harper_sk.wasm "$assets/harper-sk.wasm"
( cd native; ../scripts/third-party-licenses.py ) > "$assets/licenses/THIRD-PARTY-LICENSES"
sed "s/@@SK_COMMIT@@/$(git -C harper-sk rev-parse HEAD)/" licenses/NOTICE > "$assets/licenses/NOTICE"
for l in APACHE-2.0 MPL-2.0 CC-BY-SA-4.0; do cp "harper-sk/LICENSE-$l" "$assets/licenses/"; done
if grep -aqF -e "$cargo_home" -e "$root" "$assets/harper-sk.wasm" src/main/jniLibs/arm64-v8a/*.so; then
	echo "a path of this computer is in the result" >&2; exit 1
fi
sha256sum "$assets/harper-sk.wasm" src/main/jniLibs/arm64-v8a/libharper_android.so
