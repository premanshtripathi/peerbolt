#!/usr/bin/env bash
# Copyright (C) 2026 Premansh Tripathi
# SPDX-License-Identifier: GPL-3.0-only

# Toggle between the standardized pure-FOSS CameraX+ZXing QR scanner (default)
# and the preserved legacy mobile_scanner (ML Kit) fallback.
#
# Usage:
#   ./tools/toggle_legacy_mlkit_scanner.sh enable
#   ./tools/toggle_legacy_mlkit_scanner.sh disable
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PUBSPEC="$REPO_ROOT/app/pubspec.yaml"
QR_SCREEN="$REPO_ROOT/app/lib/features/nearby/qr_scanner_screen.dart"
PROGUARD="$REPO_ROOT/app/android/app/proguard-rules.pro"
LEGACY_DIR="$REPO_ROOT/tools/legacy_mlkit_scanner"

case "${1:-}" in
  enable)
    cp "$QR_SCREEN" "$LEGACY_DIR/qr_scanner_screen.foss.dart.bak"
    cp "$PROGUARD" "$LEGACY_DIR/proguard-rules.foss.pro.bak"
    cp "$LEGACY_DIR/qr_scanner_screen.mlkit.dart" "$QR_SCREEN"
    cp "$LEGACY_DIR/proguard-rules.mlkit.pro" "$PROGUARD"
    if ! grep -q "mobile_scanner:" "$PUBSPEC"; then
      python3 - "$PUBSPEC" <<'PY'
import sys
from pathlib import Path
p = Path(sys.argv[1])
txt = p.read_text(encoding="utf-8")
old = "  qr_flutter: ^4.1.0\n"
new = "  qr_flutter: ^4.1.0\n  mobile_scanner: ^6.0.11\n"
assert old in txt
p.write_text(txt.replace(old, new, 1), encoding="utf-8")
PY
    fi
    echo "Legacy ML Kit mobile_scanner enabled. Run: (cd app && flutter pub get)"
    ;;
  disable)
    if [[ -f "$LEGACY_DIR/qr_scanner_screen.foss.dart.bak" ]]; then
      mv "$LEGACY_DIR/qr_scanner_screen.foss.dart.bak" "$QR_SCREEN"
    else
      git -C "$REPO_ROOT" checkout -- app/lib/features/nearby/qr_scanner_screen.dart
    fi
    if [[ -f "$LEGACY_DIR/proguard-rules.foss.pro.bak" ]]; then
      mv "$LEGACY_DIR/proguard-rules.foss.pro.bak" "$PROGUARD"
    else
      git -C "$REPO_ROOT" checkout -- app/android/app/proguard-rules.pro
    fi
    python3 - "$PUBSPEC" <<'PY'
import sys
from pathlib import Path
p = Path(sys.argv[1])
lines = [l for l in p.read_text(encoding="utf-8").splitlines(True) if "mobile_scanner:" not in l]
p.write_text("".join(lines), encoding="utf-8")
PY
    echo "Standardized pure-FOSS CameraX+ZXing scanner restored. Run: (cd app && flutter pub get)"
    ;;
  *)
    echo "Usage: $0 {enable|disable}" >&2
    exit 2
    ;;
esac
