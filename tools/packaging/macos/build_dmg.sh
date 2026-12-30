#!/usr/bin/env bash
# Copyright (C) 2026 Premansh Tripathi
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"

APP_BUNDLE="${1:-$REPO_ROOT/app/build/macos/Build/Products/Release/PeerBolt.app}"
OUT_DIR="${2:-$REPO_ROOT/release-artifacts}"
LABEL="${3:-universal}"

ENTITLEMENTS="$REPO_ROOT/app/macos/Runner/Release.entitlements"
ARM64_FFI="$REPO_ROOT/core/target/aarch64-apple-darwin/release/libpeerbolt_ffi.dylib"
X64_FFI="$REPO_ROOT/core/target/x86_64-apple-darwin/release/libpeerbolt_ffi.dylib"
HOST_FFI="$REPO_ROOT/core/target/release/libpeerbolt_ffi.dylib"

ARM64_CLI="$REPO_ROOT/core/target/aarch64-apple-darwin/release/peerbolt"
X64_CLI="$REPO_ROOT/core/target/x86_64-apple-darwin/release/peerbolt"
HOST_CLI="$REPO_ROOT/core/target/release/peerbolt"

if [[ ! -d "$APP_BUNDLE" ]]; then
  echo "ERROR: PeerBolt.app not found at $APP_BUNDLE" >&2
  exit 1
fi

mkdir -p "$APP_BUNDLE/Contents/Frameworks" "$APP_BUNDLE/Contents/MacOS" "$OUT_DIR"

# Embed libpeerbolt_ffi.dylib (universal via lipo when both arches exist)
OUT_FFI="$APP_BUNDLE/Contents/Frameworks/libpeerbolt_ffi.dylib"
if [[ -f "$ARM64_FFI" && -f "$X64_FFI" ]]; then
  lipo -create -output "$OUT_FFI" "$ARM64_FFI" "$X64_FFI"
elif [[ -f "$ARM64_FFI" ]]; then
  cp -f "$ARM64_FFI" "$OUT_FFI"
elif [[ -f "$HOST_FFI" ]]; then
  cp -f "$HOST_FFI" "$OUT_FFI"
else
  echo "ERROR: No libpeerbolt_ffi.dylib found under core/target/" >&2
  exit 1
fi
/usr/bin/install_name_tool -id "@rpath/libpeerbolt_ffi.dylib" "$OUT_FFI"
echo "Embedded FFI architectures: $(lipo -info "$OUT_FFI")"

# Embed peerbolt-cli (universal via lipo when both arches exist)
OUT_CLI="$APP_BUNDLE/Contents/MacOS/peerbolt-cli"
if [[ -x "$ARM64_CLI" && -x "$X64_CLI" ]]; then
  lipo -create -output "$OUT_CLI" "$ARM64_CLI" "$X64_CLI"
  chmod +x "$OUT_CLI"
elif [[ -x "$ARM64_CLI" ]]; then
  cp -f "$ARM64_CLI" "$OUT_CLI"
  chmod +x "$OUT_CLI"
elif [[ -x "$HOST_CLI" ]]; then
  cp -f "$HOST_CLI" "$OUT_CLI"
  chmod +x "$OUT_CLI"
fi
if [[ -x "$OUT_CLI" ]]; then
  echo "Embedded CLI architectures: $(lipo -info "$OUT_CLI")"
fi

# Code-sign: Developer ID + Hardened Runtime if configured, otherwise ad-hoc
SIGN_ID="${APPLE_SIGN_IDENTITY:--}"
if [[ "$SIGN_ID" != "-" ]]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_ID" "$OUT_FFI"
  [[ -x "$OUT_CLI" ]] && codesign --force --options runtime --timestamp --sign "$SIGN_ID" "$OUT_CLI"
  codesign --force --deep --options runtime --timestamp --sign "$SIGN_ID" \
    --entitlements "$ENTITLEMENTS" "$APP_BUNDLE"
else
  codesign --force --deep --sign - --entitlements "$ENTITLEMENTS" "$APP_BUNDLE"
fi
codesign --verify --deep --strict "$APP_BUNDLE"

# 1. Portable ditto zip
ZIP_OUT="$OUT_DIR/peerbolt-macos-${LABEL}.zip"
rm -f "$ZIP_OUT"
ditto -c -k --sequesterRsrc --keepParent "$APP_BUNDLE" "$ZIP_OUT"

# 2. Compressed drag-to-Applications DMG
DMG_STAGE="$(mktemp -d)"
trap 'rm -rf "$DMG_STAGE"' EXIT
ditto "$APP_BUNDLE" "$DMG_STAGE/PeerBolt.app"
ln -s /Applications "$DMG_STAGE/Applications"

DMG_OUT="$OUT_DIR/peerbolt-macos-${LABEL}.dmg"
rm -f "$DMG_OUT"
hdiutil create \
  -volname "PeerBolt" \
  -srcfolder "$DMG_STAGE" \
  -ov \
  -format UDZO \
  "$DMG_OUT"

# Optional Apple Notarization + Stapling
if [[ "$SIGN_ID" != "-" && -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" ]]; then
  codesign --force --timestamp --sign "$SIGN_ID" "$DMG_OUT"
  xcrun notarytool submit "$DMG_OUT" \
    --apple-id "$APPLE_ID" \
    --team-id "$APPLE_TEAM_ID" \
    --password "$APPLE_APP_PASSWORD" \
    --wait
  xcrun stapler staple "$DMG_OUT"
fi

ls -lh "$ZIP_OUT" "$DMG_OUT"
