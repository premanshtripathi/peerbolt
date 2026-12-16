# PeerBolt

**Offline-first, end-to-end encrypted, cross-platform LAN file and clipboard sharing.**

PeerBolt transfers files, folders, and clipboard items directly between Android, Linux, Windows, and macOS devices over your local network—with zero cloud relays, zero accounts, and mandatory authenticated encryption after the initial handshake.

* **Website & Downloads:** [peerbolt.premansh.in](https://peerbolt.premansh.in)
* **Privacy Policy:** [`docs/PRIVACY.md`](docs/PRIVACY.md) ([peerbolt.premansh.in/privacy](https://peerbolt.premansh.in/privacy))
* **Security Policy:** [`SECURITY.md`](SECURITY.md)
* **License:** [GNU GPLv3](LICENSE) (contributions under Non-Exclusive [`CLA.md`](CLA.md))

---

## Key Features

* **Direct Local Transfers:** Discovers peers via UDP broadcast and mDNS over Wi-Fi LAN, Hotspot, Ethernet, and USB tethering—no internet connection or relay servers required.
* **End-to-End Encrypted by Default:** Uses the Noise Protocol (`Noise_XX` / `Noise_NNpsk0`) with `X25519`, `AES-256-GCM` / `ChaCha20-Poly1305`, SAS/QR identity verification, and `BLAKE3` integrity verification.
* **Hardware-Backed OS Keywrap (Fail-Closed):** Protects local device identity keys using Android Keystore, Windows DPAPI, macOS Keychain, or Linux Secret Service (`libsecret`).
* **High-Throughput & Crash-Safe:** Multi-stream TCP pipelining, adaptive Zstd compression with strict decompression-bomb bounds, positional zero-copy I/O, and versioned `PBJ1` journals for reliable resume after interruptions.
* **Cross-Platform Native UX:** Single Rust core (`core/`) paired with a Flutter UI (`app/`) supporting Android Scoped Storage (SAF), desktop system tray, granular per-device trust policies, and ephemeral clipboard staging.
* **Packager & Privacy Friendly:** Zero required telemetry (optional stats are OFF by default) with compile-time kill switches (`DISABLE_TELEMETRY=true`, `DISABLE_UPDATE_CHECK=true`, Cargo feature `disable-telemetry`) for F-Droid, Flatpak, and distro builds.

---

## Repository Layout

| Directory | Purpose |
| :--- | :--- |
| `core/` | Rust workspace (`pb-proto`, `pb-crypto`, `pb-net`, `pb-storage`, `pb-transfer`, `pb-core`, `pb-ffi`, `pb-cli`, `pb-testkit`) |
| `app/` | Flutter application (Android, Linux, Windows, macOS) + native OS platform bridges |
| `docs/` | Public documentation (`ARCHITECTURE.md`, `PROTOCOL.md`, `BUILD_AND_DEV.md`, `PRIVACY.md`, `protocol.json`) |
| `fuzz/` | `cargo-fuzz` targets for wire framing, path sanitization, and decompression safety |
| `tools/` | Verification & packaging helpers (e.g., 16 KB ELF alignment checker, Windows firewall helper) |

---

## Quick Start (Build from Source)

See [`docs/BUILD_AND_DEV.md`](docs/BUILD_AND_DEV.md) for full cross-platform prerequisites, reproducible Linux packaging, Android 16 KB ELF verification, and profiling instructions.

```bash
# 1. Build and test the Rust core + C FFI library
cd core
cargo test --workspace
cargo build --release -p pb-ffi -p pb-cli

# 2. Analyze and test the Flutter app
cd ../app
flutter pub get
flutter gen-l10n
flutter analyze
flutter test
```

---

## Documentation

* [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Crate boundaries, FFI ABI, transfer pipeline, and security invariants
* [`docs/PROTOCOL.md`](docs/PROTOCOL.md) — Wire protocol overview and normative [`docs/protocol.json`](docs/protocol.json) schema
* [`docs/BUILD_AND_DEV.md`](docs/BUILD_AND_DEV.md) — Building, packaging, release signing, and performance profiling
* [`docs/PRIVACY.md`](docs/PRIVACY.md) — Local storage boundaries, optional update checks, and default-OFF stats policy
* [`CONTRIBUTING.md`](CONTRIBUTING.md) — How to report issues, submit PRs, and run checks locally

---

## License

PeerBolt is free software licensed under the **GNU General Public License v3.0 (GPL-3.0-only)**. See [`LICENSE`](LICENSE) for full terms and [`CLA.md`](CLA.md) for contributor licensing details.
