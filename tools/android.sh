#!/bin/sh
# Builds Potluck for Android: the game as a library with cargo-ndk, then the
# app round it with Gradle (mobile/android).
#
#   tools/android.sh [arm64-v8a|x86_64] [out folder]     # build/android/potluck-VERSION-arm64.apk
#
# Wants ANDROID_HOME (the SDK, with platform 36), ANDROID_NDK_HOME (r28 or
# newer, which lines libraries up for phones with 16 KB pages), a JDK (17 or
# newer), `cargo install cargo-ndk` and the Rust target (`rustup target add
# aarch64-linux-android`, or x86_64-linux-android for the emulator).
set -eu
cd "$(dirname "$0")/.."
abi=${1:-arm64-v8a}
out=${2:-build/android}
version=${POTLUCK_VERSION:-$(tools/version.sh)}
case $abi in
arm64-v8a) triple=aarch64_linux_android short=arm64 ;;
x86_64) triple=x86_64_linux_android short=x86_64 ;;
*)
	echo "arm64-v8a or x86_64, not $abi" >&2
	exit 1
	;;
esac

# Luau would ask for the shared C++ library, which the app would then have to
# carry beside the one Bevy's Android glue has already built in
export "CXXSTDLIB_$triple=c++_static"

libs=$PWD/mobile/android/app/src/main/jniLibs
rm -rf "$libs"
cargo ndk -t "$abi" -P 26 -o "$libs" build --release --locked -p potluck-android

# minutes since 1970: goes up with every build, as Android needs to update
cd mobile/android
./gradlew --no-daemon --console=plain :app:assembleRelease "-PpotluckVersion=$version" "-PpotluckCode=$(($(date +%s) / 60))"
cd ../..
mkdir -p "$out"
apk=$out/potluck-$version-$short.apk
cp mobile/android/app/build/outputs/apk/release/app-release.apk "$apk"
echo "$apk"
