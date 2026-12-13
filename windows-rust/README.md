# Nightwell Music for Windows (Rust migration)
Experimental native client, not a feature-complete replacement for the existing C#/WPF client.
Baseline: feature/windows-desktop-redesign-20261210 @ 50c63ffb4947d3335d8ce011411f187a4eb65b93.
Shared Rust sources imported from rust/local-first-ios @ 87e047373c6a05b2ac0a46a15ed3924fe40b7b18.
The old Windows client remains unchanged until parity and runtime validation.

Run on Windows: `cargo run --manifest-path windows-rust/Cargo.toml --release`.
Build: `cargo build --manifest-path windows-rust/Cargo.toml --release`.
Tests: `cargo test --manifest-path windows-rust/Cargo.toml`.

Implemented in the initial native Rust executable: cookie/CSRF API transport, email challenge flow,
Windows device registration with Windows Credential Manager, catalog, likes, playlists,
search, virtualized rows, queue/repeat/shuffle, progressive audio file playback, volume,
seek where supported, line-synchronized lyrics, and session-local history.
Shared modules cover other features but are not yet wired to this desktop UI.

Not yet parity: exact desktop artwork-driven design/animations, cover loading, HLS and quality fallback, persistent session/library/offline files, NAS delta sync,
playback cross-device sync, equalizer, normalization/crossfade, wave/rhythm, artist pages, support,
subscriptions/family, transfer UI, karaoke word highlighting and all advanced menus/settings.
Audio decoding now starts as bytes arrive; container formats that need metadata near EOF can still delay startup. Buffer is capped at 128 MiB. Seeking is enabled after download completion. Favorites missing from the catalog are hydrated through the shared-track endpoint on background workers; failures can be retried with Refresh.
Do not ship as a production build until Windows CI and runtime integration have been verified.

## Desktop interface port
Native layout follows the December 10 WPF reference: hidden rail, centered icon tabs, transparent surfaces, artwork-derived animated workspace gradient, thumbnail cache, home rhythm and recent cards, virtualized artwork rows, full player and persistent queue. Search is debounced. Artist view currently groups locally loaded catalog tracks (artist portraits and server profiles are not ported); daily selection listing is read-only. Settings currently cover local appearance and volume only. Exact WPF visual parity, offline screen, remote handoff, advanced settings and feature parity remain unverified/incomplete.

Next UI milestone: server artist profiles, favorite artists sync, portrait requests, daily selection opening/saving, playlist/likes sorting, nickname editing and device removal confirmation, word-level karaoke and theme controls. Artwork for an unsupported external origin falls back to local track art; exact visual parity, persistence, full sound settings and runtime server testing remain incomplete.
