// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/share_intent_model.dart';
import 'package:peerbolt/core/speed_units.dart';

void main() {
  group('#41b SpeedUnit formatting & divisor alignment', () {
    test('FfiProgressTick converts speedBps using exact decimal, binary, and bit divisors', () {
      // 100,000,000 bytes/s = 800,000,000 bits/s = 100.0 MB/s = 95.367 MiB/s = 800.0 Mbps
      const tick = FfiProgressTick(
        session: 1,
        state: FfiSessionState.streaming,
        bytesDone: 50000000,
        bytesTotal: 100000000,
        totalIsFinal: true,
        filesDone: 0,
        filesTotal: 1,
        speedBps: 800000000,
        etaSeconds: 1,
        paths: [],
      );

      expect(tick.speedMBps, closeTo(100.0, 1e-6));
      expect(tick.speedMiBps, closeTo(100000000 / 1048576, 1e-6));
      expect(tick.speedMbps, closeTo(800.0, 1e-6));
    });

    test('SpeedUnit round-trips JSON and formats MB/s, MiB/s, and Mbps accurately', () {
      for (final unit in SpeedUnit.values) {
        expect(SpeedUnit.fromJson(unit.toJson()), unit);
      }
      expect(SpeedUnit.fromJson('unknown'), SpeedUnit.mbPerSec);

      expect(formatSpeedFromMBps(100.0, SpeedUnit.mbPerSec), '100.0 MB/s');
      expect(formatSpeedFromMBps(100.0, SpeedUnit.mibPerSec), '95.4 MiB/s');
      expect(formatSpeedFromMBps(100.0, SpeedUnit.mbps), '800.0 Mbps');
      expect(formatSpeedFromBps(800000000, SpeedUnit.mbps), '800.0 Mbps');
    });

    test('formatByteSize respects SpeedUnit (decimal KB/MB/GB vs binary KiB/MiB/GiB)', () {
      expect(formatByteSize(0, unit: SpeedUnit.mbPerSec), '0 B');
      expect(formatByteSize(1000, unit: SpeedUnit.mbPerSec), '1.0 KB');
      expect(formatByteSize(1000, unit: SpeedUnit.mibPerSec), '1000 B');
      expect(formatByteSize(1024, unit: SpeedUnit.mibPerSec), '1.0 KiB');
      expect(formatByteSize(1000 * 1000, unit: SpeedUnit.mbPerSec), '1.0 MB');
      expect(formatByteSize(1024 * 1024, unit: SpeedUnit.mibPerSec), '1.0 MiB');
      expect(formatByteSize(1000 * 1000 * 1000, unit: SpeedUnit.mbPerSec), '1.00 GB');
      expect(formatByteSize(1000 * 1000 * 1000, unit: SpeedUnit.mbps), '1.00 GB');
      expect(formatByteSize(1024 * 1024 * 1024, unit: SpeedUnit.mibPerSec), '1.00 GiB');
      expect(formatByteSize(1000 * 1000 * 1000, unit: SpeedUnit.mibPerSec), '953.7 MiB');
      expect(formatByteSize(1024 * 1024 * 1024, unit: SpeedUnit.mbPerSec), '1.07 GB');
    });

    test('buildTransferNotification respects SpeedUnit and uses decimal MB/s for ETA', () {
      final notifMbps = buildTransferNotification(
        session: 9,
        isReceiving: false,
        peerName: 'Pixel 9',
        bytesDone: 50 * 1000 * 1000,
        bytesTotal: 150 * 1000 * 1000,
        speedMBps: 25.0,
        filesDone: 1,
        filesTotal: 1,
        speedUnit: SpeedUnit.mbps,
      );
      // 100,000,000 remaining bytes at 25,000,000 B/s = exactly 4s left; 25 MB/s = 200.0 Mbps.
      expect(notifMbps.content, contains('50.0 MB / 150.0 MB'));
      expect(notifMbps.content, contains('200.0 Mbps'));
      expect(notifMbps.content, contains('4s left'));

      final notifMiB = buildTransferNotification(
        session: 10,
        isReceiving: true,
        peerName: 'MacBook',
        bytesDone: 0,
        bytesTotal: 100 * 1000 * 1000,
        speedMBps: 100.0,
        filesDone: 0,
        filesTotal: 1,
        speedUnit: SpeedUnit.mibPerSec,
      );
      expect(notifMiB.content, contains('0 B / 95.4 MiB'));
      expect(notifMiB.content, contains('95.4 MiB/s'));
    });

    test('PeakSpeedWindowTracker computes highest >= 1s raw window and falls back under 1s', () {
      final subSecond = PeakSpeedWindowTracker();
      subSecond.addSample(timestampMs: 0, bytesDone: 0, emaSpeedMBps: 42.5);
      subSecond.addSample(timestampMs: 400, bytesDone: 20000000, emaSpeedMBps: 68.0);
      expect(subSecond.hasFullWindow, isFalse);
      expect(subSecond.peakMBps, closeTo(68.0, 1e-6));

      final multiSecond = PeakSpeedWindowTracker();
      // Second 0->1: 40 MB transferred (40.0 MB/s)
      // Second 1->2: 90 MB transferred (90.0 MB/s peak window)
      // Second 2->3: 30 MB transferred (30.0 MB/s)
      multiSecond.addSample(timestampMs: 0, bytesDone: 0, emaSpeedMBps: 0.0);
      multiSecond.addSample(timestampMs: 500, bytesDone: 20000000, emaSpeedMBps: 40.0);
      multiSecond.addSample(timestampMs: 1000, bytesDone: 40000000, emaSpeedMBps: 40.0);
      multiSecond.addSample(timestampMs: 1500, bytesDone: 85000000, emaSpeedMBps: 70.0);
      multiSecond.addSample(timestampMs: 2000, bytesDone: 130000000, emaSpeedMBps: 80.0);
      multiSecond.addSample(timestampMs: 2500, bytesDone: 145000000, emaSpeedMBps: 60.0);
      multiSecond.addSample(timestampMs: 3000, bytesDone: 160000000, emaSpeedMBps: 50.0);

      expect(multiSecond.hasFullWindow, isTrue);
      expect(multiSecond.peakMBps, closeTo(90.0, 0.5));
    });

    test('PeakSpeedWindowTracker(useSmoothedRate: true) prevents 2x8MiB sender commit spikes', () {
      final sender = PeakSpeedWindowTracker(useSmoothedRate: true);
      // Simulate 3.4-5.2 MB/s link where an early 2x8 MiB TCP-buffer burst lands at 2.4 s (< 3.0 s warmup).
      sender.addSample(timestampMs: 0, bytesDone: 0, emaSpeedMBps: 0.0);
      sender.addSample(timestampMs: 2200, bytesDone: 8388608, emaSpeedMBps: 3.8);
      sender.addSample(timestampMs: 2400, bytesDone: 16777216, emaSpeedMBps: 6.1);
      sender.addSample(timestampMs: 3600, bytesDone: 25165824, emaSpeedMBps: 4.9);
      sender.addSample(timestampMs: 4800, bytesDone: 33554432, emaSpeedMBps: 5.2);

      expect(sender.hasFullWindow, isTrue);
      // Must suppress pre-3.0s initial-fill bursts (6.1) and raw 2x8MiB deltas (16.8), tracking steady EMA (5.2).
      expect(sender.peakMBps, closeTo(5.2, 1e-6));
    });

    test('PeakSpeedWindowTracker discards early warmup burst once full window opens', () {
      final tracker = PeakSpeedWindowTracker(useSmoothedRate: true);
      tracker.addSample(timestampMs: 0, bytesDone: 8388608, emaSpeedMBps: 16.8);
      expect(tracker.hasFullWindow, isFalse);
      expect(tracker.peakMBps, closeTo(16.8, 1e-6));

      tracker.addSample(timestampMs: 3100, bytesDone: 16777216, emaSpeedMBps: 3.9);
      expect(tracker.hasFullWindow, isTrue);
      // Direct assignment from tracker.peakMBps switches cleanly from 16.8 -> 3.9.
      expect(tracker.peakMBps, closeTo(3.9, 1e-6));
    });
  });
}
