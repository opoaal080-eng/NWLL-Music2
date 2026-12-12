#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
export CARGO_TARGET_DIR="$PWD/target"
export IPHONEOS_DEPLOYMENT_TARGET=17.0
# Host proc macros must use the macOS SDK, not Xcode's selected phone SDK.
unset SDKROOT MACOSX_DEPLOYMENT_TARGET
libs=()
for arch in ${ARCHS:?Run from Xcode}; do
  case "$PLATFORM_NAME:$arch" in
    iphoneos:arm64) triple=aarch64-apple-ios ;;
    iphonesimulator:arm64) triple=aarch64-apple-ios-sim ;;
    iphonesimulator:x86_64) triple=x86_64-apple-ios ;;
    *) echo "Unsupported platform: $PLATFORM_NAME $arch" >&2; exit 1 ;;
  esac
  cargo build --locked --release --target "$triple"
  libs+=("$CARGO_TARGET_DIR/$triple/release/libnightwell_ios.a")
done
mkdir -p "$BUILT_PRODUCTS_DIR"
xcrun lipo -create "${libs[@]}" -output "$BUILT_PRODUCTS_DIR/libnightwell_ios.a"
