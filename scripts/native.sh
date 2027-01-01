#!/usr/bin/env bash
# Builds what Gradle does not: the Rust library, the licence texts and, for the Slovak app, the Slovak
# module from the harper-sk submodule, and puts them where Gradle packs them from. Everything comes
# from source. Usage: native.sh [slovak|neutral]
#
# Needs cargo of the version in scripts/rust-version with the targets aarch64-linux-android and
# wasm32-unknown-unknown, and ANDROID_NDK_HOME. The same sources give the same files wherever they
# are built: paths of this computer are replaced and the linker writes no build id.
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
flavour=${1:-slovak}
case $flavour in slovak | neutral) ;; *) echo "slovak or neutral, not $flavour" >&2; exit 1 ;; esac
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
native_paths=$(blanket native)

if [ "$flavour" = slovak ]; then
	sk_paths=$(blanket harper-sk/plugin)
	# The dictionary is expanded once here, not on the phone.
	(
		cd harper-sk/plugin
		cargo run --locked --release -j "$jobs" --example bake_pack
		cargo build --locked --release -j "$jobs" --target wasm32-unknown-unknown \
			--config "$sk_paths" --config "target.wasm32-unknown-unknown.rustflags=[$remap]"
	)
fi

bin=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin
export CC_aarch64_linux_android=$bin/aarch64-linux-android26-clang AR_aarch64_linux_android=$bin/llvm-ar
export CFLAGS_aarch64_linux_android="-ffile-prefix-map=$cargo_home=/cargo -ffile-prefix-map=$root=/harper-android"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
(
	cd native
	cargo build --locked --release --lib -j "$jobs" --target aarch64-linux-android \
		--config "$native_paths" --config "target.aarch64-linux-android.rustflags=[$remap, '-Clink-arg=-Wl,--build-id=none']"
)

scripts/assets.sh "$flavour"
shopt -s nullglob	# the neutral app has no module
built=(src/*/assets/harper-*.wasm src/main/jniLibs/arm64-v8a/libharper_android.so)
if grep -raqF -e "$cargo_home" -e "$root" "${built[@]}"; then
	echo "a path of this computer is in the result" >&2; exit 1
fi
sha256sum "${built[@]}"
