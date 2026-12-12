#!/usr/bin/env bash
# Build the same C ABI for physical iOS devices and both simulator architectures.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
TOOLCHAIN=1.85.1
export PATH="$HOME/.cargo/bin:$PATH"
if ! command -v rustup >/dev/null 2>&1; then
  brew install rustup
fi
rustup toolchain install "$TOOLCHAIN" --profile minimal
rustup target add --toolchain "$TOOLCHAIN" aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
export CARGO_TARGET_DIR="$ROOT/build-core/target"
export IPHONEOS_DEPLOYMENT_TARGET=17.0
unset SDKROOT || true
MANIFEST="$ROOT/nightwell-core/Cargo.toml"
cargo +"$TOOLCHAIN" test --locked --manifest-path "$MANIFEST"
for target in aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios; do
  cargo +"$TOOLCHAIN" build --release --locked --manifest-path "$MANIFEST" --target "$target"
done
mkdir -p "$ROOT/build-core/simulator"
xcrun lipo -create \
  "$CARGO_TARGET_DIR/aarch64-apple-ios-sim/release/libnightwell_core.a" \
  "$CARGO_TARGET_DIR/x86_64-apple-ios/release/libnightwell_core.a" \
  -output "$ROOT/build-core/simulator/libnightwell_core.a"
rm -rf "$ROOT/build-core/NightwellCore.xcframework"
xcodebuild -create-xcframework \
  -library "$CARGO_TARGET_DIR/aarch64-apple-ios/release/libnightwell_core.a" \
  -headers "$ROOT/nightwell-core/include" \
  -library "$ROOT/build-core/simulator/libnightwell_core.a" \
  -headers "$ROOT/nightwell-core/include" \
  -output "$ROOT/build-core/NightwellCore.xcframework"
