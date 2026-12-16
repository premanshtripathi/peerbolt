# PeerBolt Architecture

PeerBolt separates protocol, cryptography, networking, and storage into a pure-Rust engine (`core/`) exposed over a narrow C ABI (`pb-ffi`) to a cross-platform Flutter client (`app/`).

---

## 1. Rust Workspace Crates (`core/crates/`)

| Crate | Responsibility |
| --- | --- |
| `pb-proto` | Wire constants, CBOR control/data frames, beacon packets, protocol limits, and canonical path sanitization (kept in lockstep with `docs/protocol.json`). |
| `pb-crypto` | `X25519` identities, `Noise_XX` / `Noise_NNpsk0` handshakes, SAS/QR derivation, `BLAKE3` hashing, and trust store serialization. |
| `pb-net` | Local interface enumeration, path scoring, UDP broadcast + mDNS discovery, and Happy-Eyeballs connection racing. |
| `pb-storage` | Scoped file sinks, positional zero-copy I/O, Android SAF file-descriptor integration, atomic rename commits, and `PBJ1` resume journals. |
| `pb-transfer` | Adaptive multi-stream TCP transfer pipeline, bounded Zstd compression, chunk scheduling, backpressure, and stage timing metrics. |
| `pb-core` | Session orchestration, incoming visibility/trust policies, rate limiters, event bus, and sanitized diagnostics logging. |
| `pb-ffi` | Stable C ABI (`libpeerbolt_ffi`) for Dart FFI, native keywrap verification, and Ed25519 `updates.json` signature verification. |
| `pb-cli` | Headless CLI (`peerbolt`) for local testing, benchmarking, and manifest tooling. |
| `pb-testkit` | Integration harnesses, chaos/fault-injection tests, and fuzz smoke tests. |

---

## 2. Native Platform Bridges (`app/`)

Each OS implements only thin platform primitives that Rust cannot access portably:

* **Android (Kotlin):** Android Keystore identity wrapping, Storage Access Framework (`ACTION_OPEN_DOCUMENT_TREE` pre-creating `Download/PeerBolt`) zero-copy file descriptors, Foreground Service lifecycle, WakeLock, and live Wi-Fi link telemetry (`WifiInfo`, without storing SSID/BSSID).
* **Linux (C++ / GTK):** `libsecret` (Secret Service) identity wrapping, desktop tray/AppIndicator integration, and file/folder launching.
* **Windows (C++ / Win32):** DPAPI identity wrapping (`CryptProtectData` / `CryptUnprotectData`), desktop launch-at-login, and optional Windows Firewall rule setup.
* **macOS (Swift):** Keychain Services identity wrapping (with ad-hoc Login Keychain fallback), App Sandbox bookmark handling, and native file reveal.

---

## 3. Core Invariants

1. **No Plaintext Fallback in Release Builds:** Engine startup requires an OS-wrapped identity key (`require_wrapped_identity`) and surfaces a recovery screen instead of silently degrading security.
2. **Explicit Trust Separation:** Incoming visibility (`Everyone`, `Trusted Only`, `Hidden`) and per-device trust policies are enforced inside `pb-core`; accepting a one-off transfer never automatically adds the sender to `Trusted Devices`.
3. **Zero-Cloud Data Plane:** All file, folder, and clipboard payloads traverse strictly local interfaces. Optional `updates.json` and opt-in stats are isolated in Dart with strict compile-time kill switches.
