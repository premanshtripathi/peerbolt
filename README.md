# PeerBolt

**Offline-first, end-to-end encrypted, high-throughput cross-platform LAN file and clipboard sharing.**

PeerBolt moves files, nested directory trees, and clipboard payloads directly between **Android, Linux, Windows, and macOS** devices over Wi-Fi LAN, mobile hotspot, Ethernet, or USB tethering—with zero cloud relays, zero accounts, and mandatory authenticated encryption after a fixed 64-byte `Hello`.

* **Website & Downloads:** [peerbolt.premansh.in](https://peerbolt.premansh.in)
* **License:** [GNU GPLv3 (`GPL-3.0-only`)](LICENSE) · Contributions under Non-Exclusive [`CLA.md`](CLA.md)
* **Security & Privacy:** [`SECURITY.md`](SECURITY.md) · [`docs/SECURITY_MODEL.md`](docs/SECURITY_MODEL.md) · [`docs/PRIVACY.md`](docs/PRIVACY.md)

---

## Architecture Overview

```mermaid
flowchart LR
    UI["Flutter App (app/)\nAndroid · Linux · Windows · macOS"]
    OS["OS Native Bridges\nKeystore · libsecret · DPAPI · Keychain\nAndroid SAF · Tray · Notifications"]
    FFI["C ABI (pb-ffi)"]
    CORE["Rust Engine (core/)\npb-proto · pb-crypto · pb-net\npb-storage · pb-transfer · pb-core"]
    LAN["Direct Local Network\nTCP 41330 · UDP 41318 · mDNS 5353"]

    UI <--> FFI
    UI <--> OS
    FFI <--> CORE
    CORE <--> LAN
```

---

## Platform Support Matrix

| Capability | Android (`arm64-v8a`) | Linux (`x86_64` / `arm64`) | Windows (`x86_64` / `arm64`) | macOS (Universal `arm64` + `x86_64`) |
| :--- | :--- | :--- | :--- | :--- |
| **OS Keywrap (Fail-Closed)** | Android Keystore | Secret Service (`libsecret`) | Windows DPAPI | Keychain Services |
| **Zero-Copy Scoped Storage** | Android SAF (`Download/PeerBolt`) | `cap-std` + `pread`/`pwrite` | `cap-std` + positional I/O | `cap-std` + Sandbox bookmarks |
| **Discovery** | UDP `PBB1` + mDNS + QR | UDP `PBB1` + mDNS + QR | UDP `PBB1` + mDNS + QR | UDP `PBB1` + mDNS + QR |
| **Max Data Streams / Buffer** | 4 streams · 64 MiB | 8 streams · 256 MiB | 8 streams · 256 MiB | 8 streams · 256 MiB |
| **Background / Desktop UX** | Foreground Service + QS Tile | GTK3 + Desktop Entry | Native Toast + Firewall Helper | App Bundle + Finder Reveal |
| **Packager Compliance** | 16 KB ELF aligned · APK/AAB · F-Droid ready | `GLIBC <= 2.35` `.deb` / `.rpm` / `.AppImage` / `.tar.gz` | Inno Setup `.exe` + self-contained MSVC `.zip` | Universal `.dmg` + `.zip` |

---

## Cryptographic & Protocol Summary

| Layer | Specification |
| :--- | :--- |
| **Handshake & Key Exchange** | `Noise_XX` (primary) / `Noise_NNpsk0` (parallel data & 120 s rejoin) over `X25519` |
| **Transport AEAD** | `AES-256-GCM` (hardware-accelerated) or `ChaCha20-Poly1305` (negotiated via `PBH1` Hello) |
| **Authentication** | Commit-before-reveal SAS (6-digit PIN + 4-word BIP-39) or single-use `peerbolt://` QR URI |
| **Integrity & Resumption** | Streaming `BLAKE3` (8 MiB segment CVs folded into file root) + versioned `PBJ1` CRC32C journal |
| **Adaptive Pipeline** | Dual-lane (`>= 1 MiB` segmented `FILE_CHUNK`, `< 1 MiB` `PACK_BLOCK` with Linux `syncfs` pack-boundary batching), dynamic streams, bounded Zstd (`<= 4 MiB` window) |
| **Update Verification** | Offline Ed25519 signature (`peerbolt-updates-manifest-v1\n`) over static HTTPS `updates.json` |
| **Telemetry & Network Policy** | Optional stats **OFF by default**; compile-time kill switches (`DISABLE_TELEMETRY`, `DISABLE_UPDATE_CHECK`, Cargo `disable-telemetry`) |

---

## Quick Start

### 1. Build & Test from Source

```bash
# Build & verify the Rust workspace (283 tests) + release FFI library and CLI
cd core
cargo test --workspace
cargo build --release -p pb-ffi -p pb-cli

# Analyze & test the Flutter client (174 tests; 457 total with Rust)
cd ../app
flutter pub get
flutter gen-l10n
flutter analyze
flutter test
```

### 2. Headless CLI Transfer (`peerbolt`)

```bash
# Discover nearby peers on the LAN
./core/target/release/peerbolt discover

# Start a receiver with a single-use peerbolt:// QR URI
./core/target/release/peerbolt recv -d ~/Downloads/PeerBolt --qr

# Send files/folders to a receiver IP:PORT or QR URI
./core/target/release/peerbolt send --target 192.168.1.50:41330 ./archive.tar.zst ./photos/
```

---

## Documentation Map

| Guide | Audience & Contents |
| :--- | :--- |
| **[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)** | Crate DAG, dual-lane transfer pipeline, memory tiers, adaptive parallelism, `pb-ffi` C ABI, and 4-OS native bridges |
| **[`docs/PROTOCOL.md`](docs/PROTOCOL.md)** | Normative byte-level wire specification (`PBH1`, Noise, 20-byte frame header, 18 frames, error codes, `PBB1`, `PBJ1`) synced to [`docs/protocol.json`](docs/protocol.json) |
| **[`docs/SECURITY_MODEL.md`](docs/SECURITY_MODEL.md)** | Threat model, adversary mitigations, rate limiters, trust state machine, signed manifest verification, and residual risks |
| **[`docs/BUILD_AND_DEV.md`](docs/BUILD_AND_DEV.md)** | Cross-platform build & packaging playbooks, `--dart-define` matrix, 8 `cargo-fuzz` targets, `tools/`, and Profiling & Cold-Disk Benchmarking Guide |
| **[`docs/CLI.md`](docs/CLI.md)** | Complete reference for `peerbolt` (`send`, `recv`, `discover`, `inspect`, `bench`, `manifest`) |
| **[`docs/PRIVACY.md`](docs/PRIVACY.md)** | Local storage paths, ephemeral clipboard TTL, Google Play Data Safety, India DPDP alignment, and 7-field opt-in stats schema |
| **[`CONTRIBUTING.md`](CONTRIBUTING.md)** | PR workflow, local verification checklist, and non-exclusive [`CLA.md`](CLA.md) |
| **[`CHANGELOG.md`](CHANGELOG.md)** | Release history and notable changes |

---

## Repository Layout

| Path | Description |
| :--- | :--- |
| `core/` | Rust workspace (`pb-proto`, `pb-crypto`, `pb-net`, `pb-storage`, `pb-transfer`, `pb-core`, `pb-ffi`, `pb-cli`, `pb-testkit`) + `deny.toml`, and 3 `cargo-fuzz` targets (`core/fuzz/`) |
| `app/` | Cross-platform Flutter client (`lib/`, `test/`, `l10n/`) and native Kotlin/C++/Swift OS bridges |
| `docs/` | Authoritative technical, protocol, security, build, CLI, and privacy documentation + `protocol.json` |
| `fuzz/` | 5 additional `cargo-fuzz` (`libFuzzer`) targets (8 total with `core/fuzz/`) covering wire headers, CBOR control frames, paths, and journal replay |
| `tools/` | 16 KB ELF alignment checker, perf bisector, icon generator, and Linux/Windows/macOS packaging & firewall helpers |

---

## License

Copyright (C) 2026 Premansh Tripathi

PeerBolt is free software licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)**. See [`LICENSE`](LICENSE) for full legal terms and [`CLA.md`](CLA.md) for contributor licensing details.
