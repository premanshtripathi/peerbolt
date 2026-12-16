// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:peerbolt/core/engine_controller.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/quick_text_helper.dart';
import 'package:peerbolt/features/transfers/send_receive_sheets.dart';

void main() {
  group('#36c strict autoCopyClipboard policy', () {
    test('honors authoritative Rust engine flag even when peer toggle differs', () {
      expect(
        QuickTextHelper.shouldAutoCopyReceivedClipboard(
          engineAutoCopyFlag: false,
          isClipboardSession: true,
          peerIsTrusted: true,
          peerAutoCopyClipboard: true,
        ),
        isFalse,
      );
      expect(
        QuickTextHelper.shouldAutoCopyReceivedClipboard(
          engineAutoCopyFlag: true,
          isClipboardSession: true,
          peerIsTrusted: false,
          peerAutoCopyClipboard: false,
        ),
        isTrue,
      );
    });

    test('never auto-copies manually accepted clipboard drops unless Trusted + toggle ON', () {
      // Untrusted / Verified peer: never auto-copy
      expect(
        QuickTextHelper.shouldAutoCopyReceivedClipboard(
          engineAutoCopyFlag: null,
          isClipboardSession: true,
          peerIsTrusted: false,
          peerAutoCopyClipboard: true,
        ),
        isFalse,
      );
      // Trusted peer with autoCopyClipboard OFF: never auto-copy
      expect(
        QuickTextHelper.shouldAutoCopyReceivedClipboard(
          engineAutoCopyFlag: null,
          isClipboardSession: true,
          peerIsTrusted: true,
          peerAutoCopyClipboard: false,
        ),
        isFalse,
      );
      // Non-clipboard transfer: never auto-copy
      expect(
        QuickTextHelper.shouldAutoCopyReceivedClipboard(
          engineAutoCopyFlag: null,
          isClipboardSession: false,
          peerIsTrusted: true,
          peerAutoCopyClipboard: true,
        ),
        isFalse,
      );
      // Trusted peer with autoCopyClipboard ON on clipboard drop: allow auto-copy
      expect(
        QuickTextHelper.shouldAutoCopyReceivedClipboard(
          engineAutoCopyFlag: null,
          isClipboardSession: true,
          peerIsTrusted: true,
          peerAutoCopyClipboard: true,
        ),
        isTrue,
      );
    });
  });

  group('#36c conditional notification Copy button & media notifications', () {
    test('suppresses Copy notification action when autoCopied is true', () {
      expect(
        QuickTextHelper.buildReceivedTextNotificationActions(autoCopied: true),
        isEmpty,
      );
      final manualActions =
          QuickTextHelper.buildReceivedTextNotificationActions(autoCopied: false);
      expect(manualActions.length, 1);
      expect(manualActions.first['id'], 'copy');
      expect(manualActions.first['label'], 'Copy');

      final autoUrlActions = QuickTextHelper.buildReceivedTextNotificationActions(
        autoCopied: true,
        hasUrl: true,
      );
      expect(autoUrlActions.map((a) => a['id']).toList(), ['open_link']);

      final manualUrlActions = QuickTextHelper.buildReceivedTextNotificationActions(
        autoCopied: false,
        hasUrl: true,
      );
      expect(manualUrlActions.map((a) => a['id']).toList(), ['copy', 'open_link']);
    });

    test('builds clipboard image and non-text drop notifications with Save/Open actions', () {
      const imageEvt = ReceivedClipboardMediaEvent(
        session: 11,
        senderName: 'Pixel',
        fileName: 'Clipboard_20261208.png',
        filePath: '/tmp/clipboard_pending/Clipboard_20261208.png',
        sizeBytes: 245760,
        isImage: true,
        itemCount: 1,
      );
      final imgSpec = QuickTextHelper.buildReceivedClipboardMediaNotification(
        imageEvt,
        '240 KB',
      );
      expect(imgSpec.title, 'Clipboard image from Pixel');
      expect(imgSpec.body, 'Clipboard_20261208.png · 240 KB');
      expect(imgSpec.actions.map((a) => a['id']).toList(), ['copy_clip', 'save_clip', 'open_clip']);

      final savedImgSpec = QuickTextHelper.buildReceivedClipboardMediaNotification(
        imageEvt,
        '240 KB',
        alreadySaved: true,
      );
      expect(savedImgSpec.actions.map((a) => a['id']).toList(), ['copy_clip', 'open_clip']);

      const autoCopiedImg = ReceivedClipboardMediaEvent(
        session: 15,
        senderName: 'Pixel',
        fileName: 'Clipboard_20261208.png',
        filePath: '/tmp/clipboard_pending/Clipboard_20261208.png',
        sizeBytes: 245760,
        isImage: true,
        itemCount: 1,
        autoCopied: true,
      );
      final autoImgSpec = QuickTextHelper.buildReceivedClipboardMediaNotification(
        autoCopiedImg,
        '240 KB',
      );
      expect(autoImgSpec.title, 'Copied image from Pixel');
      expect(autoImgSpec.actions.map((a) => a['id']).toList(), ['save_clip', 'open_clip']);

      const nonTextEvt = ReceivedClipboardMediaEvent(
        session: 12,
        senderName: 'Laptop',
        fileName: 'report.pdf',
        filePath: '/tmp/clipboard_pending/report.pdf',
        sizeBytes: 1048576,
        isImage: false,
        itemCount: 3,
      );
      final dropSpec = QuickTextHelper.buildReceivedClipboardMediaNotification(
        nonTextEvt,
        '1.0 MB',
      );
      expect(dropSpec.title, 'Clipboard drop from Laptop');
      expect(dropSpec.body, '3 items · 1.0 MB');
      expect(dropSpec.actions.map((a) => a['id']).toList(), ['save_clip', 'open_clip']);

      final directDropSpec = QuickTextHelper.buildReceivedClipboardMediaNotification(
        nonTextEvt,
        '1.0 MB',
        alreadySaved: true,
      );
      expect(directDropSpec.actions.map((a) => a['id']).toList(), ['open_clip']);
    });

    testWidgets('showReceivedClipboardMediaSheet shows Copy/Save/Open for image and disables Save once saved',
        (tester) async {
      const media = ReceivedClipboardMediaEvent(
        session: 77,
        senderName: 'Pixel',
        fileName: 'Clipboard_20261211.png',
        filePath: '/tmp/nonexistent/Clipboard_20261211.png',
        sizeBytes: 65536,
        isImage: true,
        itemCount: 1,
      );

      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            savedClipboardPathsProvider.overrideWith(
              (_) => Stream.value(const {77: '/tmp/PeerBolt/Clipboard_20261211.png'}),
            ),
          ],
          child: MaterialApp(
            home: Consumer(
              builder: (context, ref, _) => Scaffold(
                body: Center(
                  child: ElevatedButton(
                    onPressed: () => showReceivedClipboardMediaSheet(context, ref, media),
                    child: const Text('Open Sheet'),
                  ),
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Sheet'));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('clipboard_sheet_copy_image')), findsOneWidget);
      expect(find.byKey(const Key('clipboard_sheet_save')), findsOneWidget);
      expect(find.byKey(const Key('clipboard_sheet_open')), findsOneWidget);
      expect(find.text('Saved'), findsOneWidget);
      final saveBtn = tester.widget<ButtonStyleButton>(
        find.byKey(const Key('clipboard_sheet_save')),
      );
      expect(saveBtn.onPressed, isNull);
    });

    testWidgets('showReceivedClipboardMediaSheet renders non-text clipboard file drop cleanly',
        (tester) async {
      const media = ReceivedClipboardMediaEvent(
        session: 22,
        senderName: 'Workstation',
        fileName: 'notes_large.txt',
        filePath: '/tmp/nonexistent/notes_large.txt',
        sizeBytes: 98304,
        isImage: false,
        itemCount: 1,
      );

      await tester.pumpWidget(
        ProviderScope(
          child: MaterialApp(
            home: Consumer(
              builder: (context, ref, _) => Scaffold(
                body: ElevatedButton(
                  onPressed: () => showReceivedClipboardMediaSheet(context, ref, media),
                  child: const Text('Open Sheet'),
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Sheet'));
      await tester.pumpAndSettle();

      expect(find.text('Received Clipboard File'), findsOneWidget);
      expect(find.text('notes_large.txt'), findsOneWidget);
      expect(find.text('Save to Downloads'), findsOneWidget);
      expect(find.text('Open'), findsOneWidget);
    });
  });
}
