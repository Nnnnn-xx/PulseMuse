#!/usr/bin/env bash
# Build pulsemuse-core for Android ABIs and refresh UniFFI Kotlin bindings.
# Requires ANDROID_HOME (or ANDROID_SDK_ROOT) with NDK + rustup Android targets.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CORE="$ROOT/core"
APP_JAVA="$ROOT/android/app/src/main/java"
JNI_LIBS="$ROOT/android/app/src/main/jniLibs"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [ -z "$SDK" ]; then
  echo "ANDROID_HOME/ANDROID_SDK_ROOT is not set" >&2
  exit 1
fi
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* | sort -V | tail -1)}"
HOST_TAG="windows-x86_64"
case "$(uname -s)" in
  Linux*) HOST_TAG="linux-x86_64" ;;
  Darwin*) HOST_TAG="darwin-x86_64" ;;
esac
BIN="$NDK/toolchains/llvm/prebuilt/$HOST_TAG/bin"
API=29
TARGET_ROOT="${CARGO_TARGET_DIR:-$CORE/target}"

build_abi() {
  local abi="$1" triple="$2" clang="$3"
  local linker="$BIN/$clang"
  if [ -f "$linker.cmd" ]; then linker="$linker.cmd"; fi
  local upper
  upper="$(echo "$triple" | tr '[:lower:]-' '[:upper:]_')"
  export "CARGO_TARGET_${upper}_LINKER=$linker"
  export "CC_${triple//-/_}=$linker"
  export "AR_${triple//-/_}=$BIN/llvm-ar"
  export "RANLIB_${triple//-/_}=$BIN/llvm-ranlib"
  cargo build --release --lib --manifest-path "$CORE/Cargo.toml" --target "$triple"
  mkdir -p "$JNI_LIBS/$abi"
  cp "$TARGET_ROOT/$triple/release/libpulsemuse_core.so" "$JNI_LIBS/$abi/"
}

build_abi arm64-v8a aarch64-linux-android "aarch64-linux-android${API}-clang"
build_abi armeabi-v7a armv7-linux-androideabi "armv7a-linux-androideabi${API}-clang"
build_abi x86_64 x86_64-linux-android "x86_64-linux-android${API}-clang"

# Host cdylib carries the UniFFI metadata used to generate Kotlin bindings.
cargo build --lib --manifest-path "$CORE/Cargo.toml"
HOST_LIB="$TARGET_ROOT/debug/pulsemuse_core.dll"
if [ ! -f "$HOST_LIB" ]; then HOST_LIB="$TARGET_ROOT/debug/libpulsemuse_core.so"; fi
(cd "$CORE" && cargo run --features uniffi-bindgen --bin uniffi-bindgen -- \
  generate --library "$HOST_LIB" --language kotlin --out-dir "$APP_JAVA" \
  --config "$ROOT/android/uniffi.toml" --no-format)
