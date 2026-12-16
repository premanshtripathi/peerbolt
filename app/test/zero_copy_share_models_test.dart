// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:typed_data';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/share_intent_model.dart';

void main() {
  group('Batch B2 Zero-Copy StagedFdRef, FfiFdSourceItem & MemoryBlobItem', () {
    test('PendingSharePayload parses mixed local paths and Android fdRefs', () {
      final payload = PendingSharePayload.fromChannelMap({
        'paths': ['/storage/emulated/0/Download/a.pdf'],
        'fdRefs': [
          {
            'token': 'tok-1',
            'name': 'whatsapp_photo.jpg',
            'size': 204800,
            'mtimeNs': 1700000000000000000,
          },
        ],
      });
      expect(payload, isNotNull);
      expect(payload!.hasFiles, isTrue);
      expect(payload.hasFdRefs, isTrue);
      expect(payload.totalFileItemCount, 2);
      expect(payload.fdTokens, ['tok-1']);
      expect(payload.summaryLabel, '2 files ready to send');
    });

    test('PendingSharePayload with single fdRef displays provider filename', () {
      final payload = PendingSharePayload.fromChannelMap({
        'paths': <String>[],
        'fdRefs': [
          {'token': 'tok-9', 'name': 'telegram_clip.mp4', 'size': 4096},
        ],
      });
      expect(payload, isNotNull);
      expect(payload!.summaryLabel, 'telegram_clip.mp4');
    });

    test('PendingSharePayload with single MemoryBlobItem summarizes name and size', () {
      final payload = PendingSharePayload(
        memoryBlobs: [
          MemoryBlobItem(
            name: 'Screenshot_20261204.png',
            bytes: Uint8List(4096),
          ),
        ],
      );
      expect(payload.hasMemoryBlobs, isTrue);
      expect(payload.hasFiles, isTrue);
      expect(payload.summaryLabel, 'Screenshot_20261204.png (4.0 KB)');
    });

    test('FfiFdSourceItem rejects negative descriptors and serializes to Rust JSON', () {
      expect(FfiFdSourceItem.fromChannelMap({'fd': -1, 'name': 'bad.bin'}), isNull);
      final valid = FfiFdSourceItem.fromChannelMap({
        'fd': 42,
        'name': 'doc.pdf',
        'size': 12345,
        'mtime_ns': 99,
      });
      expect(valid, isNotNull);
      expect(valid!.toJson(), {
        'fd': 42,
        'name': 'doc.pdf',
        'size': 12345,
        'mtime_ns': 99,
      });
    });
  });
}
