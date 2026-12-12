# Nightwell Core

Platform-neutral Rust library, C ABI v1. No third-party Rust dependencies.
The first integration is iOS search ranking: select the best K results, then
sort only that prefix. The original recording matching and scoring remain in
Swift; the Rust implementation must preserve the existing score/provider/
ownership/original-position tie-breaks. No audio, server or UI code is changed.

Build/test on macOS: `bash scripts/build-nightwell-core-ios.sh` (before
`xcodegen generate`). CI builds a static XCFramework for arm64 devices and
arm64/x86_64 simulators. Run `cargo test --manifest-path nightwell-core/Cargo.toml --locked`
on a machine with Rust 1.85+ for platform-independent tests.

Future Android and Windows adapters can use the same fixed-width C ABI.
No change to the network API or user data is required. Performance gains
must be measured on-device, especially because metadata scoring remains Swift.
