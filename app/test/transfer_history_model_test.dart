// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/features/transfers/transfer_history_model.dart';

void main() {
  test('TransferRecord round-trips peerDeviceOS and Phase 3 telemetry fields', () {
    final rec = TransferRecord(
      id: 'rec_1',
      session: 7,
      direction: TransferDirection.received,
      status: TransferStatus.completed,
      peerName: 'Work Laptop',
      fileNames: const ['dataset.bin', 'notes.txt'],
      fileCount: 2,
      bytesTransferred: 100 * 1024 * 1024,
      totalBytes: 100 * 1024 * 1024,
      durationMs: 2500,
      avgSpeedMBps: 40.0,
      peakSpeedMBps: 52.5,
      destDir: '/home/user/Downloads/PeerBolt',
      timestamp: DateTime.utc(2026, 12, 2, 10, 0),
      transferMethod: 'Nearby Discovery',
      discoveredMedium: 'Wi-Fi 5/6 GHz',
      transportMedium: 'Wi-Fi 5/6 GHz',
      connectionCount: 3,
      rttMs: 2,
      collisionPolicy: 'AutoRename',
      peerDeviceClass: 'desktop',
      peerDeviceOs: 'linux',
      peerOsVersion: 'Ubuntu 26.04',
      peerAppVersion: '0.0.1-dev',
      peerIdShort: 'a1b2c3d4',
      localPlatform: 'android',
      localOsVersion: 'Android 13',
      localAppVersion: '0.0.1-dev',
      cipherSuite: 'AES-256-GCM',
      cryptoResolver: 'RingResolver+DefaultFallback',
      zstdUsed: true,
      wireBytes: 24 * 1024 * 1024,
      streamsPeak: 3,
      hashRetries: 1,
      resumedBytes: 16 * 1024 * 1024,
    );

    final encoded = rec.toJson();
    expect(encoded['peerDeviceOS'], 'linux');
    expect(encoded['peerOsVersion'], 'Ubuntu 26.04');
    expect(encoded['wasResumed'], isTrue);

    final decoded = TransferRecord.fromJson(encoded);
    expect(decoded.peerDeviceOs, 'linux');
    expect(decoded.peerOsVersion, 'Ubuntu 26.04');
    expect(decoded.peerAppVersion, '0.0.1-dev');
    expect(decoded.localOsVersion, 'Android 13');
    expect(decoded.localAppVersion, '0.0.1-dev');
    expect(decoded.cipherSuite, 'AES-256-GCM');
    expect(decoded.cryptoResolver, 'RingResolver+DefaultFallback');
    expect(decoded.zstdUsed, isTrue);
    expect(decoded.wireBytes, 24 * 1024 * 1024);
    expect(decoded.streamsPeak, 3);
    expect(decoded.hashRetries, 1);
    expect(decoded.resumedBytes, 16 * 1024 * 1024);
    expect(decoded.wasResumed, isTrue);
  });

  test('TransferRecord loads legacy v1 JSON cleanly without new fields', () {
    final legacy = <String, dynamic>{
      'id': 'legacy_1',
      'session': 1,
      'direction': 'sent',
      'status': 'completed',
      'peerName': 'Android Phone',
      'fileNames': ['photo.jpg'],
      'fileCount': 1,
      'bytesTransferred': 4096,
      'totalBytes': 4096,
      'durationMs': 100,
      'avgSpeedMBps': 0.04,
      'peakSpeedMBps': 0.04,
      'timestamp': '2026-11-29T12:00:00.000Z',
      'peerDeviceOS': 'android',
    };

    final decoded = TransferRecord.fromJson(legacy);
    expect(decoded.peerDeviceOs, 'android');
    expect(decoded.peerOsVersion, isNull);
    expect(decoded.cipherSuite, isNull);
    expect(decoded.wasResumed, isFalse);
  });

  test('toAnonymizedJson strips PII and buckets OS versions coarsely', () {
    final rec = TransferRecord(
      id: 'anon_1',
      session: 2,
      direction: TransferDirection.received,
      status: TransferStatus.completed,
      peerName: 'Alice Secret Laptop',
      fileNames: const ['bank_statement.pdf'],
      fileCount: 1,
      bytesTransferred: 1024 * 1024,
      totalBytes: 1024 * 1024,
      durationMs: 500,
      avgSpeedMBps: 2.0,
      peakSpeedMBps: 2.0,
      destDir: '/home/alice/Downloads/PeerBolt',
      timestamp: DateTime.utc(2026, 12, 2),
      peerDeviceOs: 'linux',
      peerOsVersion: 'Ubuntu 26.04',
      localOsVersion: 'Windows 11 Build 26100',
      cipherSuite: 'AES-256-GCM',
      errorDetail: 'Failed connecting to 192.168.1.42:41330 at /home/alice/tmp',
    );

    final anon = rec.toAnonymizedJson();
    expect(anon.containsKey('peerName'), isFalse);
    expect(anon.containsKey('fileNames'), isFalse);
    expect(anon.containsKey('destDir'), isFalse);
    expect(anon['peerOsBucket'], 'ubuntu-26.04');
    expect(anon['localOsBucket'], 'windows-11');
    expect(anon['cipherSuite'], 'AES-256-GCM');
    expect(anon['errorDetail'], contains('<ip>'));
    expect(anon['errorDetail'], contains('<home>'));
    expect(coarseOsBucket('Android 13'), 'android-13');
    expect(coarseOsBucket('macOS 15.2'), 'macos-15.2');
  });

  test('SessionCompletedEvent parses Rust pb-ffi telemetry payload', () {
    final evt = FfiEngineEvent.fromJson({
      'SessionCompleted': {
        'session': 9,
        'files': 4,
        'bytes': 8388608,
        'files_total': 5,
        'bytes_total': 10485760,
        'peer_device_class': 'phone',
        'peer_device_os': 'android',
        'peer_os_version': 'Android 13',
        'peer_app_version': '0.0.1-dev',
        'cipher_suite': 'ChaCha20-Poly1305',
        'crypto_resolver': 'RingResolver+DefaultFallback',
        'zstd_used': false,
        'wire_bytes': 8388608,
        'streams_peak': 3,
        'hash_retries': 0,
        'resumed_bytes': 2097152,
      },
    });

    expect(evt, isA<SessionCompletedEvent>());
    final completed = evt as SessionCompletedEvent;
    expect(completed.peerOsVersion, 'Android 13');
    expect(completed.peerAppVersion, '0.0.1-dev');
    expect(completed.cipherSuite, 'ChaCha20-Poly1305');
    expect(completed.cryptoResolver, 'RingResolver+DefaultFallback');
    expect(completed.zstdUsed, isFalse);
    expect(completed.wireBytes, 8388608);
    expect(completed.streamsPeak, 3);
    expect(completed.hashRetries, 0);
    expect(completed.resumedBytes, 2097152);
  });
}
