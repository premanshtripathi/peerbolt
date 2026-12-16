# Security Policy

PeerBolt is designed for hostile and untrusted local networks (such as shared Wi-Fi) with defense-in-depth across cryptography, framing, storage, and OS integration.

---

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

* **Primary (Preferred):** Use GitHub Private Vulnerability Reporting under **Security → Advisories → Report a vulnerability** on the repository.
* **Fallback Email:** `premanshtripathi@gmail.com` (use subject prefix `[PeerBolt Security]`).

Please include:

1. Affected version, OS, and build channel (GitHub Release, Google Play, F-Droid, or source commit).
2. Clear reproduction steps or a minimal proof of concept.
3. Expected impact (e.g., authentication bypass, memory safety, path traversal, DoS).

You can expect an initial acknowledgement within **72 hours** and coordinated disclosure once a fix is verified.

---

## Supported Versions

Security fixes are released on the latest `main` branch and the current minor release line. Older pre-release or development builds are not supported.

---

## Security Architecture Highlights

* **Transport Encryption & Identity:** All sessions negotiate `Noise_XX` (or `Noise_NNpsk0` for QR-bootstrapped sessions) using `X25519` and `AES-256-GCM` / `ChaCha20-Poly1305`. First-time pairing requires explicit SAS / QR verification; one-off transfers never silently auto-trust peers.
* **Fail-Closed Identity Storage:** Private identity keys are wrapped at rest using OS-native secure storage (**Android Keystore**, **Windows DPAPI**, **macOS Keychain**, or **Linux Secret Service / `libsecret`**). Release builds fail closed rather than silently falling back to plaintext keys on disk.
* **Wire & Storage Defenses:** Strict pre-allocation frame limits, bounded Zstd decompression ratios to prevent decompression bombs, canonical path sanitization blocking directory traversal and symlink escapes, and `BLAKE3` integrity checks with versioned `PBJ1` resume journals.
* **Signed Update Manifests:** Production builds verify Ed25519 domain-separated signatures on `updates.json` over HTTPS with redirect following disabled (`followRedirects = false`) and strict response-size caps.
