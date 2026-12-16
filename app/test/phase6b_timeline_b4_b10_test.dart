// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/speed_timeline.dart';
import 'package:peerbolt/core/speed_units.dart';
import 'package:peerbolt/features/transfers/transfer_history_model.dart';

void main() {
  group('#41c B4 1 Hz Speed Timeline & Sparkline + B10 Link Speed Test', () {
    test('SpeedTimelineTracker throttles to 1 Hz, preserves stream jumps, and keeps 1-hour JSON compact', () {
      final tracker = SpeedTimelineTracker();

      // Simulate 10 Hz ticks for 3600 seconds (1 hour) with 3 adaptive stream-count changes.
      for (int sec = 0; sec < 3600; sec++) {
        final streams = sec < 10 ? 1 : (sec < 60 ? 2 : (sec < 300 ? 4 : 3));
        for (int sub = 0; sub < 10; sub++) {
          tracker.recordTick(
            timestampMs: sec * 1000 + sub * 100,
            speedMBps: 40.0 + (sec % 25),
            streams: streams,
          );
        }
      }

      final samples = tracker.samples;
      expect(samples.length, lessThanOrEqualTo(SpeedTimelineTracker.maxRetainedSamples));
      expect(samples.map((s) => s.streams).toSet(), containsAll([1, 2, 4, 3]));

      final encoded = jsonEncode(encodeSpeedTimeline(samples));
      expect(encoded.length, lessThan(1200), reason: '1-hour timeline must stay <= ~1 KB');

      final decoded = decodeSpeedTimeline(jsonDecode(encoded));
      expect(decoded.length, samples.length);
      expect(decoded.first.streams, samples.first.streams);
      expect(decoded.last.sec, samples.last.sec);
    });

    test('TransferRecord persists speedTimeline in toJson, fromJson, and toAnonymizedJson', () {
      final rec = TransferRecord(
        id: 'rec_b4',
        session: 15,
        direction: TransferDirection.received,
        status: TransferStatus.completed,
        peerName: 'Phone',
        fileNames: const ['video.mp4'],
        fileCount: 1,
        bytesTransferred: 250000000,
        totalBytes: 250000000,
        durationMs: 5000,
        avgSpeedMBps: 50.0,
        peakSpeedMBps: 65.0,
        timestamp: DateTime.utc(2026, 12, 10),
        speedTimeline: const [
          SpeedTimelineSample(sec: 0, mbps: 22.0, streams: 1),
          SpeedTimelineSample(sec: 1, mbps: 48.5, streams: 2),
          SpeedTimelineSample(sec: 2, mbps: 65.0, streams: 4),
          SpeedTimelineSample(sec: 3, mbps: 61.2, streams: 4),
        ],
      );

      final roundTripped = TransferRecord.fromJson(rec.toJson());
      expect(roundTripped.speedTimeline.length, 4);
      expect(roundTripped.speedTimeline[2].streams, 4);
      expect(roundTripped.speedTimeline[2].mbps, closeTo(65.0, 0.1));

      final anon = rec.toAnonymizedJson();
      expect(anon['speedTimeline'], isA<List>());
      expect((anon['speedTimeline'] as List).length, 4);
    });

    test('FfiLinkSpeedTestResult parses throughput, RTT, and TCP_INFO metrics accurately', () {
      final res = FfiLinkSpeedTestResult.fromJson({
        'resolved_addr': '192.168.1.42:41330',
        'peer_name': 'Ubuntu Laptop',
        'cipher_suite': 'AES-256-GCM',
        'rtt_ms': 2,
        'bytes_transferred': 180000000,
        'duration_ms': 3000,
        'throughput_bps': 480000000,
        'kernel_rtt_us': 1900,
        'tcp_retransmits': 0,
        'snd_cwnd': 120,
        'delivery_rate_bps': 510000000,
      });

      expect(res.peerName, 'Ubuntu Laptop');
      expect(res.throughputMBps, closeTo(60.0, 1e-6));
      expect(res.tcpRetransmits, 0);
      expect(res.kernelRttUs, 1900);
    });

    testWidgets('SpeedSparklineChart renders peak badge and stream-count transition pill', (tester) async {
      await tester.pumpWidget(
        const MaterialApp(
          home: Scaffold(
            body: SpeedSparklineChart(
              samples: [
                SpeedTimelineSample(sec: 0, mbps: 20.0, streams: 1),
                SpeedTimelineSample(sec: 1, mbps: 50.0, streams: 2),
                SpeedTimelineSample(sec: 2, mbps: 80.0, streams: 4),
              ],
              speedUnit: SpeedUnit.mbPerSec,
            ),
          ),
        ),
      );

      expect(find.text('Peak 80.0 MB/s'), findsOneWidget);
      expect(find.text('Streams: 1→2→4 TCP'), findsOneWidget);
    });
  });
}
