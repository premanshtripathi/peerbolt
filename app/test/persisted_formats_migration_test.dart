// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/persisted_formats.dart';
import 'package:peerbolt/features/transfers/transfer_history_model.dart';

void main() {
  group('N4 Persisted Formats versioning & legacy v0 to v1 migrations', () {
    test('settings.json migrates legacy v0 (missing schemaVersion) and round-trips v1', () {
      final legacyRaw = jsonEncode({
        'deviceName': 'My Linux Laptop',
        'downloadDir': '/tmp/PeerBolt',
        'linkPreference': 'wifi',
        'minimizeToTray': true,
      });

      final decodedV0 = PersistedFormats.decodeSettingsJson(legacyRaw);
      expect(decodedV0.detectedVersion, 0);
      expect(decodedV0.migratedFromLegacy, isTrue);
      expect(decodedV0.data['schemaVersion'], kSettingsSchemaVersion);
      expect(decodedV0.data['deviceName'], 'My Linux Laptop');
      expect(decodedV0.data['linkPreference'], 'wifi');

      final encodedV1 = PersistedFormats.encodeSettingsJson(decodedV0.data);
      final decodedV1 = PersistedFormats.decodeSettingsJson(encodedV1);
      expect(decodedV1.detectedVersion, 1);
      expect(decodedV1.migratedFromLegacy, isFalse);
      expect(decodedV1.data['deviceName'], 'My Linux Laptop');
    });

    test('history.json migrates legacy v0 bare array and round-trips v1 envelope', () {
      final rec = TransferRecord(
        id: 'rec_1',
        session: 7,
        direction: TransferDirection.sent,
        status: TransferStatus.completed,
        peerName: 'Pixel 9',
        fileNames: const ['archive.tar.zst'],
        fileCount: 1,
        bytesTransferred: 4096,
        totalBytes: 4096,
        durationMs: 25,
        avgSpeedMBps: 120.5,
        peakSpeedMBps: 140.0,
        timestamp: DateTime.utc(2026, 12, 9, 10, 0, 0),
      );

      final legacyRaw = jsonEncode([rec.toJson()]);
      final decodedV0 = PersistedFormats.decodeHistoryJson(legacyRaw);
      expect(decodedV0.detectedVersion, 0);
      expect(decodedV0.migratedFromLegacy, isTrue);
      expect(decodedV0.records.length, 1);
      expect(decodedV0.records.first.peerName, 'Pixel 9');

      final encodedV1 = PersistedFormats.encodeHistoryJson(decodedV0.records);
      final envelope = jsonDecode(encodedV1) as Map<String, dynamic>;
      expect(envelope['schemaVersion'], kHistorySchemaVersion);
      expect(envelope['records'], isA<List>());

      final decodedV1 = PersistedFormats.decodeHistoryJson(encodedV1);
      expect(decodedV1.detectedVersion, 1);
      expect(decodedV1.migratedFromLegacy, isFalse);
      expect(decodedV1.records.length, 1);
      expect(decodedV1.records.first.id, 'rec_1');
    });

    test('identity.key extraction handles legacy 32B v0, 40B PBI1 v1, and rejects future v2', () {
      final rawKey = List<int>.generate(32, (i) => i + 1);
      final expectedHex =
          rawKey.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

      expect(PersistedFormats.extractIdentityKeyHexFromFileBytes(rawKey), expectedHex);

      final v1Bytes = <int>[...kIdentityFileMagic, 0x00, 0x01, 0x00, 0x00, ...rawKey];
      expect(PersistedFormats.extractIdentityKeyHexFromFileBytes(v1Bytes), expectedHex);

      final v2Bytes = <int>[...kIdentityFileMagic, 0x00, 0x02, 0x00, 0x00, ...rawKey];
      expect(PersistedFormats.extractIdentityKeyHexFromFileBytes(v2Bytes), isNull);
    });

    test('identity.key.wrapped migrates legacy raw string, round-trips v1, and guards future v2', () {
      const legacyBlob = 'deadbeefcafebabe0123456789abcdef';
      final v0 = PersistedFormats.decodeWrappedIdentityFile(legacyBlob);
      expect(v0.detectedVersion, 0);
      expect(v0.migratedFromLegacy, isTrue);
      expect(v0.unsupportedVersion, isFalse);
      expect(v0.payload, legacyBlob);

      final encodedV1 = PersistedFormats.encodeWrappedIdentityFile(v0.payload!);
      final v1 = PersistedFormats.decodeWrappedIdentityFile(encodedV1);
      expect(v1.detectedVersion, 1);
      expect(v1.migratedFromLegacy, isFalse);
      expect(v1.unsupportedVersion, isFalse);
      expect(v1.payload, legacyBlob);

      final futureRaw = jsonEncode({'schemaVersion': 2, 'payload': legacyBlob});
      final v2 = PersistedFormats.decodeWrappedIdentityFile(futureRaw);
      expect(v2.unsupportedVersion, isTrue);
      expect(v2.detectedVersion, 2);
      expect(v2.payload, isNull);
    });
  });
}
