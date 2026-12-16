# PeerBolt Flutter Client (`app/`)

Cross-platform UI and native OS integration layer for PeerBolt (Android, Linux, Windows, macOS), backed by the Rust `pb-ffi` dynamic library in [`core/`](../core).

## Documentation

* **Project overview:** [`README.md`](../README.md)
* **Architecture:** [`docs/ARCHITECTURE.md`](../docs/ARCHITECTURE.md)
* **Build, packaging & profiling guide:** [`docs/BUILD_AND_DEV.md`](../docs/BUILD_AND_DEV.md)

## Quick Commands

```bash
# Build native Rust FFI library + CLI first
(cd ../core && cargo build --release -p pb-ffi -p pb-cli)

# Generate localizations, analyze, and run Flutter tests
flutter pub get
flutter gen-l10n
flutter analyze
flutter test
```
