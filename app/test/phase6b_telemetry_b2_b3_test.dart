// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/diagnostics_export.dart';
import 'package:peerbolt/features/transfers/transfer_history_model.dart';

void main() {
  group('#41c B2 stage attribution & B3 TCP_INFO telemetry', () {
    test('SessionCompletedEvent parses stage_attribution and tcp_stats', () {
      final evt = FfiEngineEvent.fromJson({
        'SessionCompleted': {
          'session': 7,
          'files': 2,
          'bytes': 16000000,
          'stage_attribution': {
            'role': 'receiver',
            'bottleneck': 'receiver_disk',
            'stage_pct': {'write': 52.5, 'journal_fsync': 21.0, 'recv_wait': 15.0},
            'total_stage_ms': 420,
          },
          'tcp_stats': {
            'rtt_us': 2400,
            'rtt_var_us': 300,
            'total_retrans': 3,
            'snd_cwnd': 64,
            'delivery_rate_bps': 520000000,
            'samples': 4,
          },
        },
      });

      expect(evt, isA<SessionCompletedEvent>());
      final done = evt as SessionCompletedEvent;
      expect(done.stageAttribution?['bottleneck'], 'receiver_disk');
      expect(done.tcpStats?['total_retrans'], 3);
      expect(done.tcpStats?['rtt_us'], 2400);
    });

    test('TransferRecord round-trips stageAttribution & tcpStats into history and diagnostics', () {
      final rec = TransferRecord(
        id: 'rec_b2_b3',
        session: 11,
        direction: TransferDirection.sent,
        status: TransferStatus.completed,
        peerName: 'Laptop',
        fileNames: const ['archive.tar'],
        fileCount: 1,
        bytesTransferred: 100000000,
        totalBytes: 100000000,
        durationMs: 2000,
        avgSpeedMBps: 50.0,
        peakSpeedMBps: 62.5,
        timestamp: DateTime.utc(2026, 12, 10),
        stageAttribution: const {
          'role': 'sender',
          'bottleneck': 'network',
          'stage_pct': {'read': 8.0, 'compress': 2.0, 'encrypt_send': 75.0, 'ack_wait': 15.0},
          'total_stage_ms': 1950,
        },
        tcpStats: const {
          'rtt_us': 1800,
          'rtt_var_us': 250,
          'total_retrans': 1,
          'snd_cwnd': 128,
          'delivery_rate_bps': 480000000,
          'samples': 2,
        },
      );

      final roundTripped = TransferRecord.fromJson(rec.toJson());
      expect(roundTripped.stageAttribution?['bottleneck'], 'network');
      expect(roundTripped.tcpStats?['snd_cwnd'], 128);

      final anon = rec.toAnonymizedJson();
      expect((anon['stageAttribution'] as Map)['bottleneck'], 'network');
      expect((anon['tcpStats'] as Map)['total_retrans'], 1);

      final report = DiagnosticsExporter.buildReport(
        appVersion: '0.0.1-dev',
        osName: 'linux',
        osVersion: '6.11',
        telemetryCompiledOut: false,
        anonymousStatsEnabled: false,
        hardwareKeyWrapActive: true,
        hasWrappedIdentityKeyFile: true,
        hasPlaintextIdentityKeyFile: false,
        defaultCollisionPolicy: 'autoRename',
        cryptoBackend: const {'resolver': 'ring'},
        localPort: 41330,
        visibility: 'everyone',
        linkPreference: 'all',
        interfaces: const [],
        firewallStatus: 'ok',
        unredactedLogging: false,
        logFileExists: true,
        logSizeBytes: 1024,
        engineDiagnostics: const [],
        history: [rec],
      );

      final recent = report['recent_transfer_telemetry'] as List;
      expect(recent.length, 1);
      expect((recent.first as Map)['stage_attribution']['bottleneck'], 'network');
      expect((recent.first as Map)['tcp_stats']['total_retrans'], 1);
    });
  });
}
