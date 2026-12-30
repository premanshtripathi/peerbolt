#!/usr/bin/env bash
# Copyright (C) 2026 Premansh Tripathi
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"

HOST_ARCH="$(uname -m)"
APPIMAGE_ARCH="${4:-${APPIMAGE_ARCH:-$HOST_ARCH}}"
case "$APPIMAGE_ARCH" in
  x86_64|amd64|x64)
    APPIMAGE_ARCH="x86_64"
    FLUTTER_ARCH="x64"
    ;;
  aarch64|arm64)
    APPIMAGE_ARCH="aarch64"
    FLUTTER_ARCH="arm64"
    ;;
  *)
    echo "ERROR: Unsupported Linux AppImage architecture: $APPIMAGE_ARCH" >&2
    exit 1
    ;;
esac

BUNDLE_DIR="${1:-$REPO_ROOT/app/build/linux/${FLUTTER_ARCH}/release/bundle}"
CLI_BIN="${2:-$REPO_ROOT/core/target/release/peerbolt}"
OUT_APPIMAGE="${3:-$REPO_ROOT/release-artifacts/peerbolt-linux-${FLUTTER_ARCH}.AppImage}"
FFI_LIB="${FFI_LIB:-$REPO_ROOT/core/target/release/libpeerbolt_ffi.so}"

if [[ ! -x "$BUNDLE_DIR/peerbolt" ]]; then
  echo "ERROR: Flutter Linux GUI executable not found at $BUNDLE_DIR/peerbolt" >&2
  exit 1
fi
if [[ ! -x "$CLI_BIN" ]]; then
  echo "ERROR: PeerBolt CLI binary not found at $CLI_BIN" >&2
  exit 1
fi

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT
APPDIR="$WORK_DIR/PeerBolt.AppDir"

mkdir -p \
  "$APPDIR/opt/peerbolt/packaging" \
  "$APPDIR/usr/bin" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps"

cp -a "$BUNDLE_DIR/." "$APPDIR/opt/peerbolt/"
if [[ -f "$FFI_LIB" ]]; then
  cp -f "$FFI_LIB" "$APPDIR/opt/peerbolt/lib/libpeerbolt_ffi.so"
fi
if [[ ! -f "$APPDIR/opt/peerbolt/lib/libpeerbolt_ffi.so" ]]; then
  echo "ERROR: libpeerbolt_ffi.so missing from bundle and $FFI_LIB" >&2
  exit 1
fi

cp -f "$CLI_BIN" "$APPDIR/opt/peerbolt/peerbolt-cli"
chmod +x "$APPDIR/opt/peerbolt/peerbolt" "$APPDIR/opt/peerbolt/peerbolt-cli"
ln -sf ../../opt/peerbolt/peerbolt "$APPDIR/usr/bin/peerbolt"
ln -sf ../../opt/peerbolt/peerbolt-cli "$APPDIR/usr/bin/peerbolt-cli"

cp -f "$SCRIPT_DIR/ufw-peerbolt" "$SCRIPT_DIR/firewalld-peerbolt.xml" "$APPDIR/opt/peerbolt/packaging/"
cp -f "$SCRIPT_DIR/in.premansh.peerbolt.desktop" "$APPDIR/in.premansh.peerbolt.desktop"
cp -f "$SCRIPT_DIR/in.premansh.peerbolt.desktop" "$APPDIR/usr/share/applications/in.premansh.peerbolt.desktop"

ICON_PNG="$REPO_ROOT/app/linux/runner/resources/in.premansh.peerbolt.png"
if [[ ! -f "$ICON_PNG" ]]; then
  ICON_PNG="$REPO_ROOT/app/assets/brand/peerbolt_icon_1024.png"
fi
cp -f "$ICON_PNG" "$APPDIR/in.premansh.peerbolt.png"
cp -f "$ICON_PNG" "$APPDIR/.DirIcon"
cp -f "$ICON_PNG" "$APPDIR/usr/share/icons/hicolor/256x256/apps/in.premansh.peerbolt.png"

ICON_SVG="$REPO_ROOT/app/linux/runner/resources/in.premansh.peerbolt.svg"
if [[ -f "$ICON_SVG" ]]; then
  cp -f "$ICON_SVG" "$APPDIR/usr/share/icons/hicolor/scalable/apps/in.premansh.peerbolt.svg"
fi

cat <<'APPRUN' > "$APPDIR/AppRun"
#!/bin/sh
set -eu
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/opt/peerbolt/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
if [ "${1:-}" = "--cli" ]; then
  shift
  exec "$HERE/opt/peerbolt/peerbolt-cli" "$@"
fi
exec "$HERE/opt/peerbolt/peerbolt" "$@"
APPRUN
chmod +x "$APPDIR/AppRun"

TOOL="${APPIMAGETOOL:-}"
if [[ -z "$TOOL" ]]; then
  if command -v appimagetool >/dev/null 2>&1; then
    TOOL="$(command -v appimagetool)"
  else
    TOOL="$WORK_DIR/appimagetool-${APPIMAGE_ARCH}.AppImage"
    curl -fsSL \
      "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${APPIMAGE_ARCH}.AppImage" \
      -o "$TOOL"
    chmod +x "$TOOL"
  fi
fi

mkdir -p "$(dirname "$OUT_APPIMAGE")"
ARCH="$APPIMAGE_ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" --no-appstream "$APPDIR" "$OUT_APPIMAGE"
chmod +x "$OUT_APPIMAGE"
echo "Built AppImage ($APPIMAGE_ARCH): $OUT_APPIMAGE ($(du -h "$OUT_APPIMAGE" | awk '{print $1}'))"
