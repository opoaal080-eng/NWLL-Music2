#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
output="${1:-../app/build/generated/rust/jniLibs}"
ndk="${ANDROID_NDK_HOME:-${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}/ndk/27.3.13750724}"
case "$(uname -s)" in
    Linux) host=linux-x86_64 ;;
    Darwin) host=darwin-x86_64 ;;
    *) echo "Use a Linux or macOS build host" >&2; exit 1 ;;
esac
bin="$ndk/toolchains/llvm/prebuilt/$host/bin"
export CARGO_TARGET_DIR="$PWD/target"
build_abi() {
    local abi="$1" target="$2" linker="$bin/${3:-$2}26-clang"
    local key
    key=$(echo "$target" | tr 'a-z-' 'A-Z_')
    if [[ ! -x "$linker" ]]; then
        echo "Missing $linker. Install NDK r27d and set ANDROID_NDK_HOME." >&2
        exit 1
    fi
    env "CARGO_TARGET_${key}_LINKER=$linker" \
        RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384" \
        cargo build --release --locked --target "$target"
    mkdir -p "$output/$abi"
    cp "target/$target/release/libnightwell_android.so" "$output/$abi/"
}
build_abi arm64-v8a aarch64-linux-android
build_abi armeabi-v7a armv7-linux-androideabi armv7a-linux-androideabi
build_abi x86_64 x86_64-linux-android
build_abi x86 i686-linux-android
