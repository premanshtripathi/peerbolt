// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/engine_controller.dart';
import 'package:peerbolt/core/persisted_formats.dart';
import 'package:peerbolt/features/transfers/transfer_history_model.dart';

class _FakeEngineService implements PeerBoltEngineService {
  final _eventsController = StreamController<FfiEngineEvent>.broadcast();
  final _progressController = StreamController<FfiProgressTick>.broadcast();
  final _restartController = StreamController<int>.broadcast();
  int _epoch = 0;

  @override
  Stream<FfiEngineEvent> get eventsStream => _eventsController.stream;

  @override
  Stream<FfiProgressTick> get progressStream => _progressController.stream;

  @override
  Stream<int> get engineRestartStream => _restartController.stream;

  void emitEvent(FfiEngineEvent ev) => _eventsController.add(ev);
  void emitTick(FfiProgressTick tick) => _progressController.add(tick);
  void simulateRestart() => _restartController.add(++_epoch);

  @override
  void dispose() {
    _eventsController.close();
    _progressController.close();
    _restartController.close();
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  group('D4 Flutter Session Reset, Offer/SAS Tracking & Persistence Round-Trip', () {
    test('PendingOffersNotifier tracks global offers and clears on engine restart or manifest', () async {
      final fake = _FakeEngineService();
      final notifier = PendingOffersNotifier(fake);

      const offer1 = IncomingOfferEvent(
        session: 11,
        senderName: 'Pixel 9',
        roots: ['holiday.zip'],
        totalBytes: 1024 * 1024,
        totalFiles: 1,
        isFinal: true,
        hasExecutables: false,
      );
      const offer2 = IncomingOfferEvent(
        session: 12,
        senderName: 'Work Laptop',
        roots: ['notes.txt'],
        totalBytes: 512,
        totalFiles: 1,
        isFinal: true,
        hasExecutables: false,
      );

      fake.emitEvent(offer1);
      fake.emitEvent(offer2);
      await Future<void>.delayed(Duration.zero);
      expect(notifier.state.map((o) => o.session).toList(), [11, 12]);

      // Accepting session 11 moves it to Manifest -> removed from pending offers.
      fake.emitEvent(const SessionStateEvent(
        session: 11,
        state: FfiSessionState.manifest,
      ));
      await Future<void>.delayed(Duration.zero);
      expect(notifier.state.map((o) => o.session).toList(), [12]);

      // Engine restart clears all remaining pending offers synchronously.
      fake.simulateRestart();
      await Future<void>.delayed(Duration.zero);
      expect(notifier.state, isEmpty);

      notifier.dispose();
      fake.dispose();
    });

    test('ProgressTickNotifier clears active progress tick on engine restart', () async {
      final fake = _FakeEngineService();
      final notifier = ProgressTickNotifier(fake);

      fake.emitTick(const FfiProgressTick(
        session: 42,
        state: FfiSessionState.streaming,
        bytesDone: 5000,
        bytesTotal: 10000,
        totalIsFinal: true,
        filesDone: 1,
        filesTotal: 2,
        speedBps: 50 * 1024 * 1024,
        etaSeconds: 1,
        paths: [],
      ));
      await Future<void>.delayed(Duration.zero);
      expect(notifier.state?.session, 42);

      fake.simulateRestart();
      await Future<void>.delayed(Duration.zero);
      expect(notifier.state, isNull);

      notifier.dispose();
      fake.dispose();
    });

    test('settings.json and history.json persist and reload cleanly from disk', () async {
      final tmp = await Directory.systemTemp.createTemp('pb_d4_persist_');
      try {
        final settingsFile = File('${tmp.path}/settings.json');
        final historyFile = File('${tmp.path}/history.json');

        final settingsPayload = PersistedFormats.encodeSettingsJson({
          'deviceName': 'Hostel MSI',
          'downloadDir': '${tmp.path}/Downloads',
          'linkPreference': 'wifi',
          'autoUpdateCheckEnabled': true,
          'anonymousStatsEnabled': false,
        });
        await settingsFile.writeAsString(settingsPayload, flush: true);

        final loadedSettings =
            PersistedFormats.decodeSettingsJson(await settingsFile.readAsString());
        expect(loadedSettings.detectedVersion, kSettingsSchemaVersion);
        expect(loadedSettings.migratedFromLegacy, isFalse);
        expect(loadedSettings.data['deviceName'], 'Hostel MSI');
        expect(loadedSettings.data['autoUpdateCheckEnabled'], isTrue);

        final records = [
          TransferRecord(
            id: 'tx_101',
            session: 3,
            direction: TransferDirection.received,
            status: TransferStatus.completed,
            peerName: 'Android Phone',
            fileNames: const ['A.txt', 'A (1).txt'],
            fileCount: 2,
            bytesTransferred: 2048,
            totalBytes: 2048,
            durationMs: 12,
            avgSpeedMBps: 85.0,
            peakSpeedMBps: 92.4,
            timestamp: DateTime.utc(2026, 12, 9, 12, 0, 0),
          ),
        ];
        await historyFile.writeAsString(
          PersistedFormats.encodeHistoryJson(records),
          flush: true,
        );

        final loadedHistory =
            PersistedFormats.decodeHistoryJson(await historyFile.readAsString());
        expect(loadedHistory.detectedVersion, kHistorySchemaVersion);
        expect(loadedHistory.records.length, 1);
        expect(loadedHistory.records.first.fileNames, ['A.txt', 'A (1).txt']);
      } finally {
        await tmp.delete(recursive: true);
      }
    });
  });
}
