#!/bin/sh
# Builds the Android app: cross-compiles flacon-core into the APK's native libraries, generates the
# Kotlin bindings from crates/ffi, then runs Capacitor and Gradle.
#
#   scripts/android.sh            debug APK (install on a phone with `adb install -r`)
#   scripts/android.sh release    unsigned release APK
#
# Needs the Android SDK (ANDROID_HOME or ~/Library/Android/sdk), NDK 28, JDK 21, cargo-ndk
# (`cargo install cargo-ndk`) and the Rust targets: `rustup target add aarch64-linux-android
# armv7-linux-androideabi x86_64-linux-android`.
set -eu

cd "$(dirname "$0")/.."
app=crates/gui/android/app
variant=${1:-debug}

if [ -z "${JAVA_HOME:-}" ]; then
    for home in "$(/usr/libexec/java_home -v 21 2>/dev/null)" /opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home /usr/lib/jvm/java-21-openjdk-amd64; do
        [ -x "$home/bin/java" ] && export JAVA_HOME=$home && break
    done
fi
[ -n "${JAVA_HOME:-}" ] || { echo "no JDK 21 found; set JAVA_HOME" >&2; exit 1; }
[ -n "${ANDROID_HOME:-}" ] || export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/28.2.13676358}"

echo "== flacon-core -> Android ($variant)"
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o "$app/src/main/jniLibs" \
    build -p flacon-ffi --release

# The bindings describe the API, not the target, so they come from the host build: the release
# profile strips symbol tables, and uniffi reads its metadata from them.
echo "== Kotlin bindings"
cargo build -p flacon-ffi --features cli
rm -rf "$app/src/main/java/uniffi"
case "$(uname -s)" in
    Darwin) hostlib=target/debug/libflacon_ffi.dylib ;;
    *) hostlib=target/debug/libflacon_ffi.so ;;
esac
cargo run -q -p flacon-ffi --features cli --bin uniffi-bindgen -- generate \
    --library "$hostlib" --language kotlin \
    --out-dir "$app/src/main/java" --no-format

echo "== Web UI"
cd crates/gui
pnpm build
pnpm exec cap sync android

echo "== Gradle"
cd android
./gradlew "assemble${variant}" -q
apk=$(find app/build/outputs/apk -name "*$variant*.apk" | head -1)
echo "APK: crates/gui/android/$apk"
