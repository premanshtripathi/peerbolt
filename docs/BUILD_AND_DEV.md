# Build, Packaging & Profiling Guide

This guide covers building PeerBolt from source, packaging reproducible release artifacts for all four supported platforms, and profiling end-to-end transfer performance.

---

## 1. Prerequisites

* **Rust:** Stable toolchain (`rustup`, `cargo`, `clippy`, `rustfmt`).
* **Flutter:** Stable Flutter SDK with desktop/mobile targets enabled.
* **Linux:** `clang`, `cmake`, `ninja-build`, `pkg-config`, `libgtk-3-dev`, `libsecret-1-dev`, `liblzma-dev`.
* **Android (on Linux/macOS):** Android SDK + NDK (r27+ recommended for 16 KB ELF page alignment), JDK 21, `rustup target add aarch64-linux-android`, and `cargo-ndk`.
* **Windows:** Visual Studio Build Tools (Desktop development with C++), Windows SDK, and MSVC Rust target (`x86_64-pc-windows-msvc`).
* **macOS:** Xcode Command Line Tools, CocoaPods, and `aarch64-apple-darwin` (or `x86_64-apple-darwin`) Rust target.

---

## 2. Development Workflow & Tests

```bash
# 1. Rust workspace tests, lints, and release FFI/CLI binaries
cd core
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p pb-ffi -p pb-cli

# 2. Flutter codegen, static analysis, and unit/widget tests
cd ../app
flutter pub get
flutter gen-l10n
flutter analyze
flutter test
```

> **Note:** Several Flutter FFI/integration tests load the compiled `pb-ffi` shared library and release `pb-cli` executable, so run `cargo build --release -p pb-ffi -p pb-cli` before running `flutter test`.

---

## 3. Compile-Time Distribution & Privacy Flags

Packagers (F-Droid, Flatpak, AUR, Debian, Google Play) can control distribution behavior at compile time:

| Flag | Effect |
| --- | --- |
| `--dart-define=DISABLE_TELEMETRY=true` + Cargo `--features disable-telemetry` | Compiles out all optional anonymous stats networking. |
| `--dart-define=DISABLE_UPDATE_CHECK=true` | Compiles out static `updates.json` checks completely. |
| `--dart-define=DISTRIBUTION_CHANNEL=play` | Routes update prompts strictly to Google Play (never external APKs). |
| `--dart-define=UPDATES_MANIFEST_PUBKEY_HEX=<64-hex>` | Enforces Ed25519 signature verification on `updates.json`. |
| `--dart-define=STATS_ENDPOINT_URL=<https-url>` | Sets the opt-in zero-PII stats endpoint (default empty = silent no-op). |

---

## 4. Platform Release Builds

### Android (`arm64-v8a` APK / Play AAB)

```bash
# 1. Compile Rust JNI library with 16 KB ELF page alignment
cd core
RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384" \
  cargo ndk -t arm64-v8a -o ../app/android/app/src/main/jniLibs \
  build --release -p pb-ffi

# 2. Verify all LOAD segments are >= 16 KB (0x4000) aligned
cd ..
./tools/check_16kb_alignment.sh app/android/app/src/main/jniLibs/arm64-v8a/libpeerbolt_ffi.so

# 3. Run Kotlin checks and build release APK (or `flutter build appbundle --release` for Play)
(cd app/android && ./gradlew :app:compileReleaseKotlin :app:testDebugUnitTest)
(cd app && flutter build apk --release --target-platform android-arm64)
```

### Linux (`x86_64` Portable Tarball)

Build inside an Ubuntu 22.04 container (or equivalent older glibc environment) so the resulting binary stays compatible with `GLIBC <= 2.34` distributions:

```bash
(cd core && cargo build --release -p pb-ffi -p pb-cli)
(cd app && flutter pub get && flutter gen-l10n && flutter build linux --release)

# Verify max GLIBC symbol version required
objdump -T app/build/linux/x64/release/bundle/lib/libpeerbolt_ffi.so \
  | grep -oE 'GLIBC_[0-9]+\.[0-9]+' | sort -Vu | tail -n 5
```

### Windows (`x86_64` Native MSVC Zip)

Run from PowerShell on Windows 10/11:

```powershell
cd core
cargo build --release -p pb-ffi -p pb-cli

cd ..\app
flutter pub get
flutter gen-l10n
flutter build windows --release
```

Bundle `app\build\windows\x64\runner\Release\*`, `core\target\release\peerbolt.exe` (as `peerbolt-cli.exe`), `tools\packaging\windows\setup_firewall.bat`, and the MSVC runtime DLLs (`vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll`).

### macOS (`arm64` App Bundle)

```bash
(cd core && cargo build --release -p pb-ffi --target aarch64-apple-darwin)
(cd app && flutter pub get && flutter gen-l10n && flutter build macos --release)

# Embed libpeerbolt_ffi.dylib into the app bundle, fix install_name, ad-hoc sign, and archive
APP="app/build/macos/Build/Products/Release/PeerBolt.app"
mkdir -p "$APP/Contents/Frameworks"
cp core/target/aarch64-apple-darwin/release/libpeerbolt_ffi.dylib "$APP/Contents/Frameworks/"
install_name_tool -id "@rpath/libpeerbolt_ffi.dylib" "$APP/Contents/Frameworks/libpeerbolt_ffi.dylib"
codesign --force --deep --sign - "$APP"
ditto -c -k --sequesterRsrc --keepParent "$APP" dist/peerbolt-macos.zip
```

---

## 5. Performance Profiling Guide

Always separate **network ceiling**, **storage ceiling**, and **PeerBolt CPU/pipeline overhead** when diagnosing throughput or reporting benchmarks. Label every benchmark with medium (Wi-Fi 5/6/6E, 1 Gbps Ethernet, USB tethering), storage type (NVMe/UFS/eMMC), stream count, file size, and hardware.

### A. Network Ceiling (`iperf3`, `ss -ti`, `iw`)

1. **Measure raw TCP bandwidth** between the two test devices:
   ```bash
   # Receiver
   iperf3 -s
   # Sender (single stream vs. 4 parallel streams)
   iperf3 -c <receiver-ip> -t 15 -P 1
   iperf3 -c <receiver-ip> -t 15 -P 4
   ```

2. **Inspect live TCP congestion window, RTT, pacing, and retransmits** during an active PeerBolt transfer:
   ```bash
   watch -n 1 "ss -ti '( dport = :41330 or sport = :41330 )'"
   ```

3. **Check Wi-Fi PHY rate & signal quality on Linux:**
   ```bash
   iw dev <wifi-iface> link
   iw dev <wifi-iface> station dump
   ```

### B. Storage Ceiling (`fio`, `iostat`)

1. **Measure sustained sequential disk write/read speed** on the target filesystem:
   ```bash
   fio --name=seqwrite --ioengine=sync --rw=write --bs=1M --size=2G --direct=1 --filename=/tmp/pb_fio_test
   rm -f /tmp/pb_fio_test
   ```

2. **Watch disk saturation and I/O wait** while receiving large files:
   ```bash
   iostat -xz 1
   ```

### C. CPU, Async Runtime & Android Native Profiling (`perf`, `tokio-console`, `simpleperf`)

* **Linux CPU flamegraphs (`perf`):**
  ```bash
  perf record -F 99 -g --call-graph dwarf -p "$(pidof peerbolt)" -- sleep 20
  perf report
  ```

* **Async task contention (`tokio-console`):** Build with `RUSTFLAGS="--cfg tokio_unstable"` in a local debug environment to inspect task poll durations, channel backpressure, and lock contention.
* **Android native profiling (`simpleperf`):** Profile `libpeerbolt_ffi.so` on an Android device via NDK's `simpleperf/app_profiler.py` to spot JNI boundary copies, crypto hot paths, or SAF `pwrite` stalls.
* **Built-in Stage Timers & Diagnostics Export:** Use **Settings → Diagnostics → Export Diagnostics** to inspect per-transfer stage timings, active transport class, and `tcp_stats` snapshots directly from PeerBolt's engine telemetry.
