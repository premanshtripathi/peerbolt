# Changelog

All notable changes to PeerBolt are documented in this file. Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

* Offline-first Rust core (`pb-proto`, `pb-crypto`, `pb-net`, `pb-storage`, `pb-transfer`, `pb-core`, `pb-ffi`, `pb-cli`) with `Noise_XX` / `Noise_NNpsk0` E2E encryption, `BLAKE3` verification, and multi-stream TCP transfers.
* Crash-safe versioned (`PBJ1`) transfer resumption, adaptive Zstd compression with decompression-bomb bounds, and strict path-traversal sanitization.
* Cross-platform Flutter UI for Android, Linux, Windows, and macOS with English and Hindi localization, responsive layouts, and onboarding.
* Fail-closed OS keywrap across all four platforms: Android Keystore, Windows DPAPI, macOS Keychain, and Linux Secret Service (`libsecret`).
* Android Scoped Storage (SAF) zero-copy I/O with automatic `Download/PeerBolt` pre-creation and 16 KB ELF page-size alignment for `arm64-v8a`.
* Ephemeral clipboard staging with automatic 15-minute expiry and one-tap **Save to Downloads**.
* Signed static `updates.json` checker (`ETag`/`304`, 12-hour cooldown, Ed25519 verification) and default-OFF opt-in zero-PII stats client with compile-time packager kill switches.
