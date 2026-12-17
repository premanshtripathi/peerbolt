// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/share_intent_model.dart';

void main() {
  group('#29 buildTransferNotification', () {
    test('formats sending progress percentage, speed, and ETA accurately', () {
      final notif = buildTransferNotification(
        session: 7,
        isReceiving: false,
        peerName: 'Android Phone',
        bytesDone: 50 * 1024 * 1024,
        bytesTotal: 200 * 1024 * 1024,
        speedMBps: 25.0,
        filesDone: 1,
        filesTotal: 1,
      );

      expect(notif.session, 7);
      expect(notif.indeterminate, isFalse);
      expect(notif.max, 1000);
      expect(notif.progress, 250);
      expect(notif.title, 'Sending to Android Phone • 25%');
      expect(notif.content, '52.4 MB / 209.7 MB • 25.0 MB/s • 6s left');
    });

    test('formats receiving indeterminate state and multi-file fallback cleanly', () {
      final indeterminate = buildTransferNotification(
        session: 3,
        isReceiving: true,
        peerName: 'Ubuntu Laptop',
        bytesDone: 0,
        bytesTotal: 0,
        speedMBps: 0.0,
        filesDone: 0,
        filesTotal: 0,
      );
      expect(indeterminate.indeterminate, isTrue);
      expect(indeterminate.max, 0);
      expect(indeterminate.title, 'Receiving from Ubuntu Laptop...');
      expect(indeterminate.content, 'Transferring files...');

      final folderDone = buildTransferNotification(
        session: 4,
        isReceiving: true,
        peerName: 'Windows PC',
        bytesDone: 120 * 1024 * 1024,
        bytesTotal: 120 * 1024 * 1024,
        speedMBps: 0.0,
        filesDone: 201,
        filesTotal: 201,
      );
      expect(folderDone.progress, 1000);
      expect(folderDone.title, 'Receiving from Windows PC • 100%');
      expect(folderDone.content, '125.8 MB / 125.8 MB • 201 / 201 files');
    });

    test('formats ETA across seconds, minutes, and hours', () {
      expect(formatNotificationEta(0), '< 1s left');
      expect(formatNotificationEta(45), '45s left');
      expect(formatNotificationEta(125), '2m 5s left');
      expect(formatNotificationEta(3660), '1h 1m left');
    });
  });

  group('#30 PendingSharePayload', () {
    test('parses single file, multi-file, text, and peerbolt:// deep links', () {
      final single = PendingSharePayload.fromChannelMap({
        'paths': ['/sdcard/DCIM/Camera/IMG_001.jpg'],
        'text': null,
        'qrUri': null,
      });
      expect(single, isNotNull);
      expect(single!.hasFiles, isTrue);
      expect(single.summaryLabel, 'IMG_001.jpg');

      final multi = PendingSharePayload.fromChannelMap({
        'paths': ['/sdcard/a.png', '/sdcard/b.png', '/sdcard/c.png'],
      });
      expect(multi!.summaryLabel, '3 files ready to send');

      final textOnly = PendingSharePayload.fromChannelMap({
        'paths': <String>[],
        'text': 'https://example.com/demo',
      });
      expect(textOnly!.hasFiles, isFalse);
      expect(textOnly.hasText, isTrue);
      expect(textOnly.summaryLabel, 'Shared text: "https://example.com/demo"');

      final qr = PendingSharePayload.fromChannelMap({
        'paths': <String>[],
        'qrUri': 'peerbolt://j?v=1&ip=192.168.1.42&p=41330',
      });
      expect(qr!.hasQrUri, isTrue);
      expect(qr.summaryLabel, 'PeerBolt pairing link');

      expect(PendingSharePayload.fromChannelMap({'paths': <String>[]}), isNull);
    });
  });
}
