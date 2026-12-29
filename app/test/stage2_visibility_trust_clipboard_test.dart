// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'dart:io';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/engine_controller.dart';
import 'package:peerbolt/core/quick_text_helper.dart';
import 'package:peerbolt/features/peers/trusted_devices_screen.dart';

class _PolicyCall {
  final String peerId;
  final bool autoAcceptFiles;
  final bool autoAcceptClipboard;
  final bool autoCopyClipboard;
  final int? maxSessionBytes;

  const _PolicyCall({
    required this.peerId,
    required this.autoAcceptFiles,
    required this.autoAcceptClipboard,
    required this.autoCopyClipboard,
    this.maxSessionBytes,
  });
}

class _FakeTrustedPeersNotifier extends TrustedPeersNotifier {
  final List<_PolicyCall> policyCalls = <_PolicyCall>[];

  _FakeTrustedPeersNotifier(List<FfiTrustedPeer> initial)
      : super(PeerBoltEngineService()) {
    state = initial;
  }

  @override
  void refresh() {}

  @override
  void setTrust(String peerId, FfiTrustLevel level) {
    state = [
      for (final p in state)
        if (p.peerIdHex == peerId)
          FfiTrustedPeer(
            peerIdHex: p.peerIdHex,
            displayName: p.displayName,
            trustLevel: level,
            lastSeenEpochMs: p.lastSeenEpochMs,
            autoAcceptFiles: level == FfiTrustLevel.trusted,
            autoAcceptClipboard: false,
            autoCopyClipboard: false,
          )
        else
          p,
    ];
  }

  @override
  void setPolicy({
    required String peerId,
    required bool autoAcceptFiles,
    required bool autoAcceptClipboard,
    required bool autoCopyClipboard,
    int? maxSessionBytes,
  }) {
    policyCalls.add(_PolicyCall(
      peerId: peerId,
      autoAcceptFiles: autoAcceptFiles,
      autoAcceptClipboard: autoAcceptClipboard,
      autoCopyClipboard: autoCopyClipboard,
        maxSessionBytes: maxSessionBytes,
    ));
    state = [
      for (final p in state)
        if (p.peerIdHex == peerId)
          FfiTrustedPeer(
            peerIdHex: p.peerIdHex,
            displayName: p.displayName,
            trustLevel: p.trustLevel,
            lastSeenEpochMs: p.lastSeenEpochMs,
            autoAcceptFiles: autoAcceptFiles,
            autoAcceptClipboard: autoAcceptClipboard,
            autoCopyClipboard: autoCopyClipboard,
            maxSessionBytes: maxSessionBytes ?? p.maxSessionBytes,
          )
        else
          p,
    ];
  }
}

void main() {
  group('Stage 2 model & clipboard deserialization', () {
    test('FfiPeerInfo parses is_trusted and trusted_peer_id_hex', () {
      final peer = FfiPeerInfo.fromJson({
        'peer_id_hex': 'aabbccdd',
        'display_name': 'Pixel 8',
        'device_class': 'phone',
        'device_os': 'android',
        'addresses': ['192.168.1.20:41330'],
        'best_link_class': 'Wifi5or6GHz',
        'last_seen_epoch_ms': 1700000000000,
        'is_trusted': true,
        'trusted_peer_id_hex': '0123456789abcdef0123456789abcdef',
      });

      expect(peer.isTrusted, isTrue);
      expect(peer.trustedPeerIdHex, '0123456789abcdef0123456789abcdef');
      expect(peer.displayName, 'Pixel 8');
    });

    test('FfiTrustedPeer parses granular policy toggles with safe defaults', () {
      final trusted = FfiTrustedPeer.fromJson({
        'peer_id_hex': '0123456789abcdef0123456789abcdef',
        'display_name': 'Work Laptop',
        'trust_level': 'Trusted',
        'last_seen_epoch_ms': 1700000000000,
        'auto_accept_files': false,
        'auto_accept_clipboard': true,
        'auto_copy_clipboard': true,
        'max_session_bytes': 104857600,
      });

      expect(trusted.trustLevel, FfiTrustLevel.trusted);
      expect(trusted.autoAcceptFiles, isFalse);
      expect(trusted.autoAcceptClipboard, isTrue);
      expect(trusted.autoCopyClipboard, isTrue);
      expect(trusted.maxSessionBytes, 104857600);

      final verified = FfiTrustedPeer.fromJson({
        'peer_id_hex': 'fedcba9876543210fedcba9876543210',
        'display_name': 'Friend Phone',
        'trust_level': 'Verified',
        'last_seen_epoch_ms': 1700000000000,
      });
      expect(verified.autoAcceptFiles, isFalse);
      expect(verified.autoAcceptClipboard, isFalse);
      expect(verified.autoCopyClipboard, isFalse);
    });

    test('IncomingOfferEvent parses is_clipboard flag', () {
      final evt = FfiEngineEvent.fromJson({
        'IncomingOffer': {
          'session': 7,
          'peer_id': 'peer123',
          'peer_name': 'Laptop',
          'root_names': ['PeerBolt_Note.pbnote.txt'],
          'bytes_est': 42,
          'files_est': 1,
          'dirs_est': 0,
          'has_executables_hint': false,
          'is_clipboard': true,
        },
      });

      expect(evt, isA<IncomingOfferEvent>());
      final offer = evt as IncomingOfferEvent;
      expect(offer.isClipboard, isTrue);
      expect(offer.session, 7);
    });

    test('ReceivedQuickTextEvent tracks autoCopied state', () {
      const qt = ReceivedQuickTextEvent(
        session: 9,
        senderName: 'Laptop',
        text: 'https://example.com',
        urls: ['https://example.com'],
        filePath: '/tmp/clipboard_pending/note.pbnote.txt',
        autoCopied: true,
      );
      expect(qt.autoCopied, isTrue);
      expect(qt.primaryUrl, 'https://example.com');
    });

    test('QuickTextHelper detects clipboard images and saves collision-safely', () async {
      expect(QuickTextHelper.isClipboardImageFilename('Clipboard_20261204.png'), isTrue);
      expect(QuickTextHelper.isClipboardImageFilename('photo.JPEG'), isTrue);
      expect(QuickTextHelper.isClipboardImageFilename('shot.webp'), isTrue);
      expect(QuickTextHelper.isClipboardImageFilename('IMG_0001.HEIC'), isTrue);
      expect(QuickTextHelper.isClipboardImageFilename('photo.heif'), isTrue);
      expect(QuickTextHelper.isClipboardImageFilename('note.pbnote.txt'), isFalse);
      expect(QuickTextHelper.isClipboardImageFilename('script.sh'), isFalse);

      final tmp = await Directory.systemTemp.createTemp('pb_clip_save_test_');
      try {
        final staged = File('${tmp.path}${Platform.pathSeparator}Clipboard_1.png');
        await staged.writeAsBytes([1, 2, 3, 4]);
        final destDir = '${tmp.path}${Platform.pathSeparator}downloads';

        final first = await QuickTextHelper.saveStagedFileToDirectory(
          sourcePath: staged.path,
          destDir: destDir,
        );
        final second = await QuickTextHelper.saveStagedFileToDirectory(
          sourcePath: staged.path,
          destDir: destDir,
        );

        expect(first.endsWith('Clipboard_1.png'), isTrue);
        expect(second.endsWith('Clipboard_1_1.png'), isTrue);
        expect(await File(first).readAsBytes(), [1, 2, 3, 4]);
        expect(await File(second).readAsBytes(), [1, 2, 3, 4]);
      } finally {
        await tmp.delete(recursive: true);
      }
    });
    test('PeersNotifier._upsertPeer preserves isTrusted & trustedPeerIdHex across merges', () async {
      final ctrl = StreamController<FfiEngineEvent>.broadcast();
      final notifier = PeersNotifier.fromStreams(ctrl.stream);
      try {
        ctrl.add(const PeerFoundEvent(FfiPeerInfo(
          peerIdHex: 'tok1111',
          displayName: 'My Phone',
          deviceClass: 'phone',
          addresses: ['192.168.1.40:41330'],
          linkClass: FfiLinkClass.wifi5or6GHz,
          lastSeenEpochMs: 1000,
          isTrusted: true,
          trustedPeerIdHex: '0123456789abcdef0123456789abcdef',
        )));
        await Future<void>.delayed(Duration.zero);
        expect(notifier.state.single.isTrusted, isTrue);

        // Second PeerUpdated on same host preserves trust metadata
        ctrl.add(const PeerUpdatedEvent(FfiPeerInfo(
          peerIdHex: 'tok1111',
          displayName: 'My Phone',
          deviceClass: 'phone',
          addresses: ['192.168.1.40:41330'],
          linkClass: FfiLinkClass.wifi5or6GHz,
          lastSeenEpochMs: 2000,
          isTrusted: true,
          trustedPeerIdHex: '0123456789abcdef0123456789abcdef',
        )));
        await Future<void>.delayed(Duration.zero);
        expect(notifier.state.single.isTrusted, isTrue);
        expect(notifier.state.single.trustedPeerIdHex, '0123456789abcdef0123456789abcdef');

        // Revocation update clears trust badge
        ctrl.add(const PeerUpdatedEvent(FfiPeerInfo(
          peerIdHex: 'tok1111',
          displayName: 'My Phone',
          deviceClass: 'phone',
          addresses: ['192.168.1.40:41330'],
          linkClass: FfiLinkClass.wifi5or6GHz,
          lastSeenEpochMs: 3000,
          isTrusted: false,
        )));
        await Future<void>.delayed(Duration.zero);
        expect(notifier.state.single.isTrusted, isFalse);
        expect(notifier.state.single.trustedPeerIdHex, isNull);
      } finally {
        notifier.dispose();
        await ctrl.close();
      }
    });
  });

  group('TrustedDevicesScreen granular policy toggles', () {
    testWidgets('shows granular switches for Trusted peer and wires setPolicy',
        (tester) async {
      final fakeNotifier = _FakeTrustedPeersNotifier([
        const FfiTrustedPeer(
          peerIdHex: '0123456789abcdef0123456789abcdef',
          displayName: 'My Phone',
          trustLevel: FfiTrustLevel.trusted,
          lastSeenEpochMs: 1700000000000,
          autoAcceptFiles: true,
          autoAcceptClipboard: false,
          autoCopyClipboard: false,
        ),
      ]);

      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            trustedPeersProvider.overrideWith((_) => fakeNotifier),
          ],
          child: const MaterialApp(home: TrustedDevicesScreen()),
        ),
      );

      expect(find.text('Trusted Device'), findsOneWidget);
      expect(find.text('Auto-accept files & folders'), findsOneWidget);
      expect(find.text('Auto-accept clipboard drops'), findsOneWidget);
      expect(find.text('Auto-copy received clipboard'), findsOneWidget);

      // Enable auto-accept clipboard drops
      await tester.tap(find.text('Auto-accept clipboard drops'));
      await tester.pumpAndSettle();

      expect(fakeNotifier.policyCalls.length, 1);
      expect(fakeNotifier.policyCalls.last.autoAcceptClipboard, isTrue);
      expect(fakeNotifier.policyCalls.last.autoCopyClipboard, isFalse);

      // Now auto-copy switch is enabled and tappable
      await tester.tap(find.text('Auto-copy received clipboard'));
      await tester.pumpAndSettle();

      expect(fakeNotifier.policyCalls.length, 2);
      expect(fakeNotifier.policyCalls.last.autoCopyClipboard, isTrue);
    });

    testWidgets('allows entering any custom auto-accept file size limit (MB/GB/TB or Unlimited)',
        (tester) async {
      const peerId = '0123456789abcdef0123456789abcdef';
      final fakeNotifier = _FakeTrustedPeersNotifier([
        const FfiTrustedPeer(
          peerIdHex: peerId,
          displayName: 'My Laptop',
          trustLevel: FfiTrustLevel.trusted,
          lastSeenEpochMs: 1700000000000,
          autoAcceptFiles: true,
          autoAcceptClipboard: false,
          autoCopyClipboard: false,
          maxSessionBytes: 2 * 1024 * 1024 * 1024,
        ),
      ]);

      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            trustedPeersProvider.overrideWith((_) => fakeNotifier),
          ],
          child: const MaterialApp(home: TrustedDevicesScreen()),
        ),
      );

      // Tap the size limit button (defaults to 2 GB)
      await tester.tap(find.byKey(const Key('auto_accept_size_$peerId')));
      await tester.pumpAndSettle();

      // Enter custom size: 15.5 GB
      await tester.enterText(find.byType(TextField), '15.5');
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      expect(fakeNotifier.policyCalls.length, 1);
      expect(
        fakeNotifier.policyCalls.last.maxSessionBytes,
        (15.5 * 1000 * 1000 * 1000).round(),
      );

      // Re-open and choose Unlimited
      await tester.tap(find.byKey(const Key('auto_accept_size_$peerId')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Unlimited').last);
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      expect(fakeNotifier.policyCalls.length, 2);
      expect(fakeNotifier.policyCalls.last.maxSessionBytes, kUnlimitedAutoAcceptBytes);
    });
  });
}
