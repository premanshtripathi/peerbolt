// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/engine_controller.dart';

void main() {
  group('Phase 8 Step B3 — Android Scoped Storage URI Routing & Formatting', () {
    const mediaStoreDefault = 'mediastore://Download/PeerBolt';
    const customSafTree =
        'content://com.android.externalstorage.documents/tree/primary%3ADocuments%2FPeerBoltInbox';

    test('identifies virtual MediaStore and SAF content URIs accurately', () {
      expect(PeerBoltEngineService.isAndroidScopedStorageUri(mediaStoreDefault), isTrue);
      expect(PeerBoltEngineService.isAndroidScopedStorageUri(customSafTree), isTrue);
      expect(
        PeerBoltEngineService.isAndroidScopedStorageUri('/storage/emulated/0/Download/PeerBolt'),
        isFalse,
      );
    });

    test('formats virtual MediaStore and SAF tree URIs into human-readable folder labels', () {
      expect(
        PeerBoltEngineService.formatDisplayDownloadDir(mediaStoreDefault),
        'Downloads/PeerBolt',
      );
      expect(
        PeerBoltEngineService.formatDisplayDownloadDir(customSafTree),
        'Internal Storage/Documents/PeerBoltInbox',
      );
      expect(
        PeerBoltEngineService.formatDisplayDownloadDir('/home/user/Downloads/PeerBolt'),
        '/home/user/Downloads/PeerBolt',
      );
    });

    test('migrates legacy Android POSIX paths to MediaStore Scoped Storage while preserving SAF trees', () {
      expect(
        PeerBoltEngineService.resolveEffectiveDownloadDir(
          savedDir: '/storage/emulated/0/Download/PeerBolt',
          defaultDir: mediaStoreDefault,
          isAndroid: true,
          isMacOS: false,
        ),
        mediaStoreDefault,
      );
      expect(
        PeerBoltEngineService.resolveEffectiveDownloadDir(
          savedDir: '/storage/emulated/0/Android/data/in.premansh.peerbolt/files/PeerBolt',
          defaultDir: mediaStoreDefault,
          isAndroid: true,
          isMacOS: false,
        ),
        mediaStoreDefault,
      );
      expect(
        PeerBoltEngineService.resolveEffectiveDownloadDir(
          savedDir: customSafTree,
          defaultDir: mediaStoreDefault,
          isAndroid: true,
          isMacOS: false,
        ),
        customSafTree,
      );
    });
  });
}
