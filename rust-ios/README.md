# Nightwell Music — Rust iOS migration

The new client lives here, isolated from the existing Swift app. Rust source owns UI (Dioxus RSX), state and HTTPS requests; Dioxus uses the platform WebView. No hand-written Swift, Objective-C or JavaScript is needed for this slice. The existing iOS implementation remains a reference, not a dependency of the Rust binary.

## Run
Core: `cargo test --lib --no-default-features`.
iOS: install Dioxus CLI 0.6, Xcode and the Rust iOS targets; from this folder use `dx serve --platform ios` (mobile feature). A device package needs signing. No verified IPA yet.

## Migration status
- Track and lyric schemas, queue insertion/removal, favorite reconciliation, local title/artist filtering, navigation scroll revisions, retry/progress policies.
- API: device headers, in-memory cookies/CSRF, login/registration/code submission, persistent sandbox install ID, catalog/search, favorites, playlist CRUD and track membership, lyrics.
- Foreground experimental audio uses authenticated full-file fetch and a 32 MiB cap; not a streaming or background player.
- Not yet migrated: durable session/keychain and offline audio, HLS/native media controls, recommendations, EQ/Acoustic, synchronized lyric rendering, widgets/Live Activities, artists, transfer/ML, premium/family, themes parity, full device flows.
- Source baseline: release/ios-stable and feature/local-first-ios-20261205; existing platform releases untouched.

No production server change is required for this slice. Do not treat this experimental branch as a production release.
