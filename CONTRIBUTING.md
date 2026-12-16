# Contributing to PeerBolt

Contributions—bug reports, security hardening, translations, documentation, and pull requests—are welcome.

---

## Before You Start

1. **Search existing issues and PRs** to avoid duplicate work.
2. **Keep changes focused:** Open a small, single-purpose PR rather than mixing refactors with new features.
3. **Contributor License Agreement (CLA):** By submitting a pull request, you agree to the non-exclusive [`CLA.md`](CLA.md) (you retain full copyright in your work). Include a `Signed-off-by: Your Name <your@email>` trailer in your commits and check the CLA box in the PR template.

---

## Local Verification Checklist

Run the relevant checks before opening a pull request:

```bash
# Rust workspace checks
cd core
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p pb-ffi -p pb-cli

# Flutter checks
cd ../app
flutter pub get
flutter gen-l10n
flutter analyze
flutter test
```

If you change wire constants, frame tags, or protocol limits in `pb-proto`, update `docs/protocol.json` and confirm `cargo test -p pb-proto --test protocol_json_sync` passes.

---

## Reporting Bugs

Use the **Bug Report** issue template and include:

* PeerBolt version and OS on both sender and receiver.
* Network topology (Wi-Fi LAN, hotspot, Ethernet, USB tethering).
* Sanitized diagnostics export from **Settings → Diagnostics** (usernames, paths, and IPv4 addresses are redacted by default).
