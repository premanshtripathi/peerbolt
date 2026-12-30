#!/usr/bin/env bash
# Copyright (C) 2026 Premansh Tripathi
# SPDX-License-Identifier: GPL-3.0-only

# PeerBolt Automated Loopback Performance Bisect & Regression Gate (B7 / #44)
#
# Usage:
#   bash tools/bisect_perf.sh
#   MIN_LARGE_FAST_MBS=800 MIN_LARGE_SAFE_MBS=700 git bisect run bash tools/bisect_perf.sh
#
# Exit codes (compatible with `git bisect run`):
#   0   = Performance met or exceeded all configured floors
#   1   = Throughput regression detected (below configured floor)
#   125 = Build failed (tells `git bisect` to skip this commit)

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BENCH_LARGE_MB="${BENCH_LARGE_MB:-128}"
BENCH_SMALL_COUNT="${BENCH_SMALL_COUNT:-200}"
BENCH_CONNS="${BENCH_CONNS:-4}"

MIN_LARGE_FAST_MBS="${MIN_LARGE_FAST_MBS:-0}"
MIN_LARGE_SAFE_MBS="${MIN_LARGE_SAFE_MBS:-0}"
MIN_SMALL_FILES_PER_SEC="${MIN_SMALL_FILES_PER_SEC:-0}"

echo "=== PeerBolt Perf Gate (large=${BENCH_LARGE_MB} MiB, small=${BENCH_SMALL_COUNT} files, conns=${BENCH_CONNS}) ==="

# Build pb-cli in release mode; exit 125 so git bisect skips unbuildable commits.
if ! cargo build --release --manifest-path "${REPO_ROOT}/core/Cargo.toml" -p pb-cli; then
    echo "[SKIP] cargo build failed; returning git-bisect skip code 125." >&2
    exit 125
fi

# Prefer /dev/shm (tmpfs) on Linux to remove local disk/fsync variance from regression checks.
if [[ -d /dev/shm && -w /dev/shm ]]; then
    BENCH_TMP="$(mktemp -d /dev/shm/peerbolt-bench.XXXXXX)"
else
    BENCH_TMP="$(mktemp -d)"
fi
trap 'rm -rf "${BENCH_TMP}"' EXIT

OUTPUT="$(TMPDIR="${BENCH_TMP}" "${REPO_ROOT}/core/target/release/peerbolt" bench \
    --large-mb "${BENCH_LARGE_MB}" \
    --small-count "${BENCH_SMALL_COUNT}" \
    --connections "${BENCH_CONNS}")"

echo "${OUTPUT}"

python3 - "${OUTPUT}" "${MIN_LARGE_FAST_MBS}" "${MIN_LARGE_SAFE_MBS}" "${MIN_SMALL_FILES_PER_SEC}" <<'PARSE_BENCH_PY'
import re, sys

output = sys.argv[1]
min_fast = float(sys.argv[2])
min_safe = float(sys.argv[3])
min_small_fps = float(sys.argv[4])

m_large_fast = re.search(
    r"End-to-End Large File Goodput \(Fast[^)]*\):\s*([0-9.]+)\s*MB/s",
    output,
)
m_large_safe = re.search(
    r"End-to-End Large File Goodput \(Safe[^)]*\):\s*([0-9.]+)\s*MB/s",
    output,
)
m_small = re.search(
    r"End-to-End Small File Pack Goodput \([^)]*Fast\):\s*([0-9.]+)\s*MB/s(?:\s*\([^)]*\))?,\s*([0-9.]+)\s*files/sec",
    output,
)

if not m_large_fast or not m_large_safe or not m_small:
    print("[ERROR] Could not parse benchmark output.", file=sys.stderr)
    sys.exit(125)

large_fast = float(m_large_fast.group(1))
large_safe = float(m_large_safe.group(1))
small_mbs = float(m_small.group(1))
small_fps = float(m_small.group(2))

print(
    f"Parsed metrics: large_fast={large_fast:.2f} MB/s (floor {min_fast:.2f}), "
    f"large_safe={large_safe:.2f} MB/s (floor {min_safe:.2f}), "
    f"small_pack={small_mbs:.2f} MB/s / {small_fps:.1f} files/s (floor {min_small_fps:.1f})"
)

failed = False
if large_fast < min_fast:
    print(f"[REGRESSION] large_fast {large_fast:.2f} MB/s < {min_fast:.2f} MB/s", file=sys.stderr)
    failed = True
if large_safe < min_safe:
    print(f"[REGRESSION] large_safe {large_safe:.2f} MB/s < {min_safe:.2f} MB/s", file=sys.stderr)
    failed = True
if small_fps < min_small_fps:
    print(f"[REGRESSION] small_fps {small_fps:.1f} files/s < {min_small_fps:.1f} files/s", file=sys.stderr)
    failed = True

if failed:
    sys.exit(1)

print("[PASS] Benchmark meets all configured performance thresholds.")
PARSE_BENCH_PY
