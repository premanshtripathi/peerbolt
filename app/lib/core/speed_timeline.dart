// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:math' as math;
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'speed_units.dart';

/// A single 1 Hz throughput + active-stream-count observation (#41c / B4).
class SpeedTimelineSample {
  /// Elapsed seconds since transfer start.
  final int sec;

  /// Canonical decimal `MB/s` throughput at [sec].
  final double mbps;

  /// Active parallel TCP data stream count at [sec].
  final int streams;

  /// Optional live Wi-Fi RSSI in dBm sampled at 1 Hz on Android (#41d / C1).
  final int? rssiDbm;

  /// Optional live Wi-Fi PHY link speed in Mbps sampled at 1 Hz on Android (#41d / C1).
  final int? linkSpeedMbps;

  const SpeedTimelineSample({
    required this.sec,
    required this.mbps,
    required this.streams,
    this.rssiDbm,
    this.linkSpeedMbps,
  });

  /// Compact JSON tuple `[sec, speed_1dp, streams]` (or 5-element when radio metrics present).
  List<num?> toCompactJson() => (rssiDbm != null || linkSpeedMbps != null)
      ? <num?>[
          sec,
          double.parse(mbps.toStringAsFixed(1)),
          streams,
          rssiDbm,
          linkSpeedMbps,
        ]
      : <num?>[
          sec,
          double.parse(mbps.toStringAsFixed(1)),
          streams,
        ];

  static SpeedTimelineSample? fromCompactJson(dynamic raw) {
    if (raw is List && raw.length >= 3) {
      final sec = (raw[0] as num?)?.toInt();
      final mbps = (raw[1] as num?)?.toDouble();
      final streams = (raw[2] as num?)?.toInt();
      final rssiDbm = raw.length >= 4 ? (raw[3] as num?)?.toInt() : null;
      final linkSpeedMbps = raw.length >= 5 ? (raw[4] as num?)?.toInt() : null;
      if (sec != null && mbps != null && streams != null) {
        return SpeedTimelineSample(
          sec: sec < 0 ? 0 : sec,
          mbps: mbps.isFinite && mbps >= 0 ? mbps : 0.0,
          streams: streams < 1 ? 1 : streams,
          rssiDbm: rssiDbm,
          linkSpeedMbps: linkSpeedMbps,
        );
      }
    }
    return null;
  }
}

/// Decodes a persisted compact speed timeline list safely.
List<SpeedTimelineSample> decodeSpeedTimeline(dynamic raw) {
  if (raw is! List) return const <SpeedTimelineSample>[];
  final out = <SpeedTimelineSample>[];
  for (final item in raw) {
    final s = SpeedTimelineSample.fromCompactJson(item);
    if (s != null) out.add(s);
  }
  return out;
}

/// Encodes a speed timeline into compact JSON tuples.
List<List<num?>> encodeSpeedTimeline(List<SpeedTimelineSample> samples) =>
    samples.map((s) => s.toCompactJson()).toList();

/// Accumulates 1 Hz speed & stream-count samples while bounding memory and
/// serialized JSON size (`<= ~1 KB` even for hour-long transfers, #41c / B4).
class SpeedTimelineTracker {
  /// Maximum retained points; once exceeded, pairs are compacted while
  /// preserving stream-count transition points.
  static const int maxRetainedSamples = 72;

  final List<SpeedTimelineSample> _samples = <SpeedTimelineSample>[];
  int? _startMs;
  int _lastRecordedMs = -10000;

  /// Records an incoming 10 Hz progress tick; appends at most 1 sample/s
  /// (or immediately when active stream count changes). Returns `true` if updated.
  bool recordTick({
    required int timestampMs,
    required double speedMBps,
    required int streams,
    int? rssiDbm,
    int? linkSpeedMbps,
  }) {
    _startMs ??= timestampMs;
    final cleanStreams = streams < 1 ? 1 : streams;
    final cleanSpeed =
        (speedMBps.isFinite && speedMBps >= 0) ? speedMBps : 0.0;
    final streamChanged =
        _samples.isNotEmpty && _samples.last.streams != cleanStreams;

    if (_samples.isNotEmpty &&
        !streamChanged &&
        (timestampMs - _lastRecordedMs) < 1000) {
      return false;
    }

    final sec = math.max(0, ((timestampMs - _startMs!) / 1000).round());
    if (_samples.isNotEmpty && _samples.last.sec == sec && !streamChanged) {
      _samples[_samples.length - 1] = SpeedTimelineSample(
        sec: sec,
        mbps: cleanSpeed,
        streams: cleanStreams,
        rssiDbm: rssiDbm,
        linkSpeedMbps: linkSpeedMbps,
      );
    } else {
      _samples.add(SpeedTimelineSample(
        sec: sec,
        mbps: cleanSpeed,
        streams: cleanStreams,
        rssiDbm: rssiDbm,
        linkSpeedMbps: linkSpeedMbps,
      ));
    }
    _lastRecordedMs = timestampMs;

    if (_samples.length > maxRetainedSamples) {
      _compact();
    }
    return true;
  }

  void _compact() {
    if (_samples.length <= maxRetainedSamples) return;
    final compacted = <SpeedTimelineSample>[];
    int i = 0;
    while (i < _samples.length) {
      final cur = _samples[i];
      if (i + 1 < _samples.length) {
        final next = _samples[i + 1];
        // Preserve stream-count transition points intact so overlays stay truthful.
        if (cur.streams != next.streams) {
          compacted.add(cur);
          compacted.add(next);
        } else {
          compacted.add(SpeedTimelineSample(
            sec: next.sec,
            mbps: (cur.mbps + next.mbps) / 2.0,
            streams: next.streams,
            rssiDbm: next.rssiDbm ?? cur.rssiDbm,
            linkSpeedMbps: next.linkSpeedMbps ?? cur.linkSpeedMbps,
          ));
        }
        i += 2;
      } else {
        compacted.add(cur);
        i += 1;
      }
    }
    _samples
      ..clear()
      ..addAll(compacted);
  }

  List<SpeedTimelineSample> get samples =>
      List<SpeedTimelineSample>.unmodifiable(_samples);
}

/// Compact sparkline chart overlaying throughput and adaptive stream-count changes (#41c / B4).
class SpeedSparklineChart extends StatelessWidget {
  final List<SpeedTimelineSample> samples;
  final SpeedUnit speedUnit;
  final double height;

  const SpeedSparklineChart({
    super.key,
    required this.samples,
    required this.speedUnit,
    this.height = 56,
  });

  @override
  Widget build(BuildContext context) {
    if (samples.length < 2) return const SizedBox.shrink();

    final colorScheme = Theme.of(context).colorScheme;
    final peakDecimal =
        samples.fold<double>(0.0, (m, s) => s.mbps > m ? s.mbps : m);
    final streamChanges = <({int index, int streams})>[];
    for (int i = 1; i < samples.length; i++) {
      if (samples[i].streams != samples[i - 1].streams) {
        streamChanges.add((index: i, streams: samples[i].streams));
      }
    }

    return RepaintBoundary(
      child: Container(
        height: height,
        padding: const EdgeInsets.fromLTRB(8, 6, 8, 4),
        decoration: BoxDecoration(
          color: colorScheme.surfaceContainerLow,
          borderRadius: BorderRadius.circular(10),
          border: Border.all(
            color: colorScheme.outlineVariant.withValues(alpha: 0.5),
          ),
        ),
        child: Stack(
          children: [
            Positioned.fill(
              child: CustomPaint(
                painter: _SparklinePainter(
                  samples: samples,
                  lineColor: colorScheme.primary,
                  fillColor: colorScheme.primary.withValues(alpha: 0.14),
                  markerColor: colorScheme.tertiary,
                  streamChangeIndices: streamChanges.map((e) => e.index).toList(),
                ),
              ),
            ),
            Positioned(
              top: 0,
              right: 0,
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                decoration: BoxDecoration(
                  color: colorScheme.surface.withValues(alpha: 0.85),
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Text(
                  'Peak ${formatSpeedFromMBps(peakDecimal, speedUnit)}',
                  style: TextStyle(
                    fontSize: 10,
                    fontWeight: FontWeight.w600,
                    color: colorScheme.onSurfaceVariant,
                  ),
                ),
              ),
            ),
            if (streamChanges.isNotEmpty)
              Positioned(
                bottom: 0,
                left: 0,
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                  decoration: BoxDecoration(
                    color: colorScheme.tertiaryContainer.withValues(alpha: 0.85),
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: Text(
                    'Streams: ${samples.first.streams}→${streamChanges.map((e) => e.streams).join('→')} TCP',
                    style: TextStyle(
                      fontSize: 9.5,
                      fontWeight: FontWeight.w600,
                      color: colorScheme.onTertiaryContainer,
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }
}

class _SparklinePainter extends CustomPainter {
  final List<SpeedTimelineSample> samples;
  final Color lineColor;
  final Color fillColor;
  final Color markerColor;
  final List<int> streamChangeIndices;

  _SparklinePainter({
    required this.samples,
    required this.lineColor,
    required this.fillColor,
    required this.markerColor,
    required this.streamChangeIndices,
  });

  @override
  void paint(Canvas canvas, Size size) {
    if (samples.length < 2 || size.width <= 0 || size.height <= 0) return;

    final maxVal = samples.fold<double>(
      1.0,
      (m, s) => s.mbps > m ? s.mbps : m,
    );
    final dx = size.width / (samples.length - 1);
    const topPad = 4.0;
    final usableH = math.max(1.0, size.height - topPad - 2.0);

    final linePath = Path();
    final fillPath = Path();

    for (int i = 0; i < samples.length; i++) {
      final x = i * dx;
      final norm = (samples[i].mbps / maxVal).clamp(0.0, 1.0);
      final y = size.height - 2.0 - (norm * usableH);
      if (i == 0) {
        linePath.moveTo(x, y);
        fillPath.moveTo(x, size.height);
        fillPath.lineTo(x, y);
      } else {
        linePath.lineTo(x, y);
        fillPath.lineTo(x, y);
      }
    }
    fillPath.lineTo(size.width, size.height);
    fillPath.close();

    canvas.drawPath(fillPath, Paint()..color = fillColor);

    final markerPaint = Paint()
      ..color = markerColor.withValues(alpha: 0.7)
      ..strokeWidth = 1.2
      ..style = PaintingStyle.stroke;
    for (final idx in streamChangeIndices) {
      final x = idx * dx;
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), markerPaint);
    }

    canvas.drawPath(
      linePath,
      Paint()
        ..color = lineColor
        ..strokeWidth = 1.8
        ..strokeJoin = StrokeJoin.round
        ..style = PaintingStyle.stroke,
    );
  }

  @override
  bool shouldRepaint(covariant _SparklinePainter oldDelegate) =>
      oldDelegate.samples != samples ||
      oldDelegate.lineColor != lineColor ||
      oldDelegate.streamChangeIndices.length != streamChangeIndices.length;
}
