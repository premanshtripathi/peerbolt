# PeerBolt Wire Protocol

The machine-readable normative protocol specification lives in [`docs/protocol.json`](protocol.json) and is enforced continuously by `cargo test -p pb-proto --test protocol_json_sync`.

---

## 1. Discovery & Connection Setup

* **Local Discovery:** Peers announce presence on local subnets via UDP beacons and mDNS (`_peerbolt._tcp.local.`), advertising protocol version, ephemeral capabilities, and reachable endpoints without exposing private device metadata.
* **Connection Racing:** Senders score candidate local addresses (preferring wired Ethernet / USB-Ethernet and 5/6 GHz Wi-Fi over slower paths) and race TCP connections cleanly.

---

## 2. Cryptographic Handshake & Authentication

* **Cipher Suite:** Noise Protocol (`Noise_XX` for standard peer sessions; `Noise_NNpsk0` for QR-bootstrapped sessions) using `X25519`, `AES-256-GCM` or `ChaCha20-Poly1305`, and `BLAKE3` key derivation.
* **Verification:** First-time pairing derives a Short Authentication String (SAS) bound to the Noise handshake hash so both users can verify identity out-of-band before marking a device as trusted.
* **Zero Plaintext Payloads:** Metadata, filenames, clipboard payloads, and file chunks are only transmitted after transport encryption is established.

---

## 3. Framing, Transfer & Resumption

* **Bounded CBOR Framing:** Control messages use compact CBOR with hard upper bounds on frame sizes, item counts, and nested path depth defined in `pb-proto::limits` and `docs/protocol.json`.
* **Adaptive Multi-Stream Pipeline:** Large files split across parallel encrypted streams to saturate modern Wi-Fi 6 / Gigabit Ethernet links while small files avoid per-file handshake overhead.
* **Safe Compression:** Compressible streams may use Zstd with strict per-chunk output ceilings to mitigate decompression bombs; already-compressed formats (video, archives, JPEGs) bypass compression automatically.
* **Integrity & Resume (`PBJ1`):** Completed blocks are verified with `BLAKE3` and recorded in a versioned binary journal (`.peerbolt.journal`). Interrupted transfers resume from verified offsets and atomically commit only after full verification.
