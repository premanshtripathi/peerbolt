// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

/// Speed unit display preferences and peak-speed window tracker (#41b / B5).
///
/// Canonical internal rate convention:
/// - Wire & engine ticks carry bits per second (`speed_bps`).
/// - Stored history (`avgSpeedMBps`, `peakSpeedMBps`) and `FfiProgressTick.speedMBps`
///   use exact **decimal MB/s** (`1 MB/s = 1,000,000 bytes/s = 8,000,000 bits/s`)
///   matching OS, Wi-Fi, and competitor speed reporting.
/// - Users can switch display formatting to binary `MiB/s` (`1,048,576 bytes/s`)
///   or `Mbps` (`1,000,000 bits/s`) without altering stored history values.
enum SpeedUnit {
  mbPerSec('mb_s', 'MB/s', 'Decimal sizes & speeds (1 MB = 1,000,000 B)'),
  mibPerSec('mib_s', 'MiB/s', 'Binary IEC sizes & speeds (1 MiB = 1,048,576 B)'),
  mbps('mbps', 'Mbps', 'Megabits/s (matches Wi-Fi & Ethernet link rates)');

  final String storageKey;
  final String label;
  final String description;

  const SpeedUnit(this.storageKey, this.label, this.description);

  String toJson() => storageKey;

  static SpeedUnit fromJson(dynamic raw) {
    final s = raw?.toString().toLowerCase().trim() ?? '';
    return switch (s) {
      'mib_s' || 'mib/s' || 'mibps' => SpeedUnit.mibPerSec,
      'mbps' || 'mbit/s' => SpeedUnit.mbps,
      _ => SpeedUnit.mbPerSec,
    };
  }
}

const double kDecimalMegabyte = 1000000.0;
const double kBinaryMebibyte = 1048576.0;

/// Converts canonical decimal `MB/s` to the requested display unit.
double convertDecimalMBps(double decimalMBps, SpeedUnit unit) {
  if (decimalMBps <= 0 || decimalMBps.isNaN || decimalMBps.isInfinite) {
    return 0.0;
  }
  return switch (unit) {
    SpeedUnit.mbPerSec => decimalMBps,
    SpeedUnit.mibPerSec => decimalMBps * (kDecimalMegabyte / kBinaryMebibyte),
    SpeedUnit.mbps => decimalMBps * 8.0,
  };
}

/// Formats only the numeric component of a canonical decimal `MB/s` rate.
String formatSpeedValueFromMBps(
  double decimalMBps,
  SpeedUnit unit, {
  int fractionDigits = 1,
}) {
  return convertDecimalMBps(decimalMBps, unit).toStringAsFixed(fractionDigits);
}

/// Formats a canonical decimal `MB/s` rate with its matching unit suffix.
String formatSpeedFromMBps(
  double decimalMBps,
  SpeedUnit unit, {
  int fractionDigits = 1,
}) {
  return '${formatSpeedValueFromMBps(decimalMBps, unit, fractionDigits: fractionDigits)} ${unit.label}';
}

/// Formats raw bits-per-second directly in the requested [SpeedUnit].
String formatSpeedFromBps(
  int bitsPerSec,
  SpeedUnit unit, {
  int fractionDigits = 1,
}) {
  return formatSpeedFromMBps(
    bitsPerSec / 8000000.0,
    unit,
    fractionDigits: fractionDigits,
  );
}

/// Returns true when file/folder sizes should use IEC binary units (`KiB`/`MiB`/`GiB`/`TiB`, base 1024).
bool usesBinaryByteUnits(SpeedUnit unit) => unit == SpeedUnit.mibPerSec;

/// Formats a byte count using exact base-matched units for the user's selected [SpeedUnit]:
/// - [SpeedUnit.mibPerSec] -> base 1024 (`B`, `KiB`, `MiB`, `GiB`, `TiB`)
/// - [SpeedUnit.mbPerSec] / [SpeedUnit.mbps] -> base 1000 (`B`, `KB`, `MB`, `GB`, `TB`)
String formatByteSize(int bytes, {SpeedUnit unit = SpeedUnit.mbPerSec}) {
  if (bytes <= 0) return '0 B';
  final binary = usesBinaryByteUnits(unit);
  final k = binary ? 1024.0 : 1000.0;
  final kSq = k * k;
  final kCu = kSq * k;
  final kQuad = kCu * k;
  if (bytes < k) return '$bytes B';
  if (bytes < kSq) {
    return '${(bytes / k).toStringAsFixed(1)} ${binary ? 'KiB' : 'KB'}';
  }
  if (bytes < kCu) {
    return '${(bytes / kSq).toStringAsFixed(1)} ${binary ? 'MiB' : 'MB'}';
  }
  if (bytes < kQuad) {
    return '${(bytes / kCu).toStringAsFixed(2)} ${binary ? 'GiB' : 'GB'}';
  }
  return '${(bytes / kQuad).toStringAsFixed(2)} ${binary ? 'TiB' : 'TB'}';
}

/// Tracks peak transfer throughput over a >= 1.0 s window (#41b).
///
/// - Smooth receivers (`useSmoothedRate: false`) compute the highest >= 1.0 s
///   sliding window of verified decoded bytes.
/// - `UnitCommit`-quantized senders (`useSmoothedRate: true`) track the engine's
///   per-stream time-normalized EMA after a >= 1.0 s warmup so batched 8 MiB
///   commits never artificially inflate peak speed.
/// - Ultra-fast transfers finishing in under 1.0 s fall back to peak EMA speed.
class PeakSpeedWindowTracker {
  final bool useSmoothedRate;
  final List<({int ms, int bytes})> _samples = <({int ms, int bytes})>[];
  int? _firstSampleMs;
  double _peakWindowMBps = 0.0;
  double _peakEmaMBps = 0.0;
  bool _hasFullWindow = false;

  PeakSpeedWindowTracker({this.useSmoothedRate = false});

  /// Records a progress observation at [timestampMs] (monotonic/epoch ms).
  void addSample({
    required int timestampMs,
    required int bytesDone,
    required double emaSpeedMBps,
  }) {
    _firstSampleMs ??= timestampMs;
    if (emaSpeedMBps > _peakEmaMBps && emaSpeedMBps.isFinite) {
      _peakEmaMBps = emaSpeedMBps;
    }

    if (useSmoothedRate) {
      if ((timestampMs - _firstSampleMs!) >= 3000) {
        _hasFullWindow = true;
        if (emaSpeedMBps > _peakWindowMBps && emaSpeedMBps.isFinite) {
          _peakWindowMBps = emaSpeedMBps;
        }
      }
      return;
    }

    if (_samples.isNotEmpty) {
      final last = _samples.last;
      if (timestampMs < last.ms) {
        return;
      }
      if (bytesDone < last.bytes) {
        // SegmentNack rollback: reset window anchor so future deltas stay truthful.
        _samples.clear();
      }
    }

    _samples.add((ms: timestampMs, bytes: bytesDone));

    // Prune samples older than 1.5 s while keeping the newest anchor >= 1.0 s ago.
    while (_samples.length >= 2 && (timestampMs - _samples[1].ms) >= 1000) {
      _samples.removeAt(0);
    }

    if (_samples.length >= 2) {
      final oldest = _samples.first;
      final dtMs = timestampMs - oldest.ms;
      if (dtMs >= 1000 && bytesDone >= oldest.bytes) {
        _hasFullWindow = true;
        final deltaBytes = bytesDone - oldest.bytes;
        final windowMBps = (deltaBytes / kDecimalMegabyte) / (dtMs / 1000.0);
        if (windowMBps > _peakWindowMBps && windowMBps.isFinite) {
          _peakWindowMBps = windowMBps;
        }
      }
    }
  }

  /// Whether at least one full >= 1.0 s measurement window was observed.
  bool get hasFullWindow => _hasFullWindow;

  /// Peak speed in canonical decimal `MB/s`.
  double get peakMBps => _hasFullWindow ? _peakWindowMBps : _peakEmaMBps;
}
