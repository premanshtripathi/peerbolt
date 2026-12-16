// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:typed_data';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/quick_text_helper.dart';
import 'package:peerbolt/core/share_intent_model.dart';

void main() {
  group('Batch B3 RichClipboardPayload', () {
    test('parses copied files & Android staged fdRefs into PendingSharePayload', () {
      final clip = RichClipboardPayload.fromChannelMap({
        'kind': 'files',
        'paths': ['/home/user/demo.pdf'],
        'fdRefs': [
          {'token': 'tok-clip-1', 'name': 'photo.jpg', 'size': 8192},
        ],
      });
      expect(clip.kind, RichClipboardKind.files);
      final pending = clip.toPendingSharePayload();
      expect(pending, isNotNull);
      expect(pending!.paths, ['/home/user/demo.pdf']);
      expect(pending.fdTokens, ['tok-clip-1']);
      expect(pending.summaryLabel, '2 files ready to send');
    });

    test('parses raw clipboard PNG screenshot into RAM MemoryBlobItem', () {
      final pngBytes = Uint8List.fromList([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
      final clip = RichClipboardPayload.fromChannelMap({
        'kind': 'image',
        'mime': 'image/png',
        'name': 'Clipboard_20261204_044500.png',
        'bytes': pngBytes,
      });
      expect(clip.kind, RichClipboardKind.image);
      final pending = clip.toPendingSharePayload();
      expect(pending, isNotNull);
      expect(pending!.memoryBlobs.length, 1);
      expect(pending.memoryBlobs.first.name, 'Clipboard_20261204_044500.png');
      expect(pending.memoryBlobs.first.bytes, pngBytes);
    });

    test('parses plain text and treats blank or unknown payloads as empty', () {
      final textClip = RichClipboardPayload.fromChannelMap({
        'kind': 'text',
        'text': 'https://example.com',
      });
      expect(textClip.kind, RichClipboardKind.text);
      expect(textClip.toPendingSharePayload()?.sharedText, 'https://example.com');

      expect(RichClipboardPayload.fromChannelMap({'kind': 'text', 'text': '   '}).isEmpty, isTrue);
      expect(RichClipboardPayload.fromChannelMap({'kind': 'empty'}).isEmpty, isTrue);
      expect(RichClipboardPayload.fromChannelMap(null).isEmpty, isTrue);
    });
  });

  group('Batch B3 Tiered QuickTextHelper (64 KiB popup vs 1 MiB text file)', () {
    test('uses .pbnote.txt up to 64 KiB and .txt above 64 KiB', () {
      final now = DateTime(2026, 12, 4, 4, 50, 12);
      final smallName = QuickTextHelper.buildTieredTextFilename(
        now,
        QuickTextHelper.inlineAutoPopupMaxBytes,
      );
      expect(smallName, 'PeerBolt_Note_20261204_045012.pbnote.txt');
      expect(QuickTextHelper.isQuickTextFilename(smallName), isTrue);

      final largeName = QuickTextHelper.buildTieredTextFilename(
        now,
        QuickTextHelper.inlineAutoPopupMaxBytes + 1,
      );
      expect(largeName, 'PeerBolt_Text_20261204_045012.txt');
      expect(QuickTextHelper.isQuickTextFilename(largeName), isFalse);
    });
  });
}
