#!/usr/bin/env bash
# Copyright (C) 2026 Premansh Tripathi
# SPDX-License-Identifier: GPL-3.0-only

# PeerBolt Android 16 KB ELF Alignment Verification Script
# Defined in docs/PLAN_V2.md (§8.2, §13.2 & F-40)
#
# Inspects an ELF shared library (.so) using readelf -lW (or objdump -p)
# and asserts that all LOAD program header segments have alignment >= 16384 (0x4000).

set -euo pipefail

TARGET_SO="${1:-}"

if [[ -z "${TARGET_SO}" ]]; then
    echo "Usage: $0 <path-to-shared-library.so>" >&2
    exit 1
fi

if [[ ! -f "${TARGET_SO}" ]]; then
    echo "Error: File '${TARGET_SO}' not found." >&2
    exit 1
fi

REQUIRED_ALIGNMENT=16384 # 0x4000 (16 KB)

echo "=== PeerBolt 16 KB ELF Alignment Checker ==="
echo "Inspecting: ${TARGET_SO}"

# Check for readelf availability
if command -v readelf >/dev/null 2>&1; then
    LOAD_LINES=$(readelf -lW "${TARGET_SO}" | grep -E "^[[:space:]]*LOAD" || true)
elif command -v llvm-readelf >/dev/null 2>&1; then
    LOAD_LINES=$(llvm-readelf -lW "${TARGET_SO}" | grep -E "^[[:space:]]*LOAD" || true)
elif command -v objdump >/dev/null 2>&1; then
    LOAD_LINES=$(objdump -p "${TARGET_SO}" | grep -E "^[[:space:]]*LOAD" || true)
else
    echo "Error: Neither readelf, llvm-readelf nor objdump found in PATH." >&2
    exit 1
fi

if [[ -z "${LOAD_LINES}" ]]; then
    echo "Error: No LOAD segments found in '${TARGET_SO}'." >&2
    exit 1
fi

SEGMENT_COUNT=0
FAILED=0

while IFS= read -r line; do
    [[ -z "$line" ]] && continue
    SEGMENT_COUNT=$((SEGMENT_COUNT + 1))
    
    # In readelf -lW, Align is the last column
    ALIGN_STR=$(echo "$line" | awk '{print $NF}')
    
    # Convert hex or dec to decimal integer
    if [[ "${ALIGN_STR}" =~ ^0x[0-9a-fA-F]+$ ]]; then
        ALIGN_VAL=$((ALIGN_STR))
    elif [[ "${ALIGN_STR}" =~ ^[0-9]+$ ]]; then
        ALIGN_VAL=$((ALIGN_STR))
    else
        echo "Error: Unrecognized alignment format '${ALIGN_STR}' in segment ${SEGMENT_COUNT}: $line" >&2
        FAILED=1
        continue
    fi
    
    printf "  Segment %d: align=%s (%d bytes) ... " "${SEGMENT_COUNT}" "${ALIGN_STR}" "${ALIGN_VAL}"
    if (( ALIGN_VAL < REQUIRED_ALIGNMENT )); then
        printf "FAILED (Required >= 0x4000 / 16384 bytes)\n"
        FAILED=1
    else
        printf "PASS\n"
    fi
done <<< "${LOAD_LINES}"

echo "------------------------------------------------"
if (( FAILED != 0 )); then
    echo "[FAIL] ${TARGET_SO} does NOT comply with Android 16 KB page-size requirement!" >&2
    exit 1
fi

echo "[PASS] Verified: All ${SEGMENT_COUNT} LOAD segment(s) in ${TARGET_SO} are >= 16 KB (0x4000) page-aligned."
exit 0

