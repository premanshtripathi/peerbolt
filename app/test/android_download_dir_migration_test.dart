// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/engine_controller.dart';

void main() {
  const publicAndroidDir = '/storage/emulated/0/Download/PeerBolt';

  group('Android default receive folder migration', () {
    test('detects all Android app-private and cache fallback paths', () {
      expect(
        PeerBoltEngineService.isAndroidAppPrivatePath(
          '/storage/emulated/0/Android/data/dev.peerbolt/files/PeerBolt',
        ),
        isTrue,
      );
      expect(
        PeerBoltEngineService.isAndroidAppPrivatePath(
          '/data/user/0/dev.peerbolt/app_flutter/PeerBolt',
        ),
        isTrue,
      );
      expect(
        PeerBoltEngineService.isAndroidAppPrivatePath(
          '/data/data/dev.peerbolt/app_flutter/PeerBolt',
        ),
        isTrue,
      );
      expect(
        PeerBoltEngineService.isAndroidAppPrivatePath(
          '/data/user/0/dev.peerbolt/cache/PeerBoltReceived',
        ),
        isTrue,
      );
      expect(
        PeerBoltEngineService.isAndroidAppPrivatePath(publicAndroidDir),
        isFalse,
      );
      expect(
        PeerBoltEngineService.isAndroidAppPrivatePath(
          '/storage/emulated/0/Documents/MyTransfers',
        ),
        isFalse,
      );
    });

    test('migrates stale Android app-private paths to public Downloads/PeerBolt', () {
      for (final stale in const [
        '/storage/emulated/0/Android/data/dev.peerbolt/files/PeerBolt',
        '/data/user/0/dev.peerbolt/app_flutter/PeerBolt',
        '/data/data/dev.peerbolt/app_flutter/PeerBolt',
        '/data/user/0/dev.peerbolt/cache/PeerBoltReceived',
        '',
      ]) {
        final resolved = PeerBoltEngineService.resolveEffectiveDownloadDir(
          savedDir: stale,
          defaultDir: publicAndroidDir,
          isAndroid: true,
          isMacOS: false,
        );
        expect(resolved, equals(publicAndroidDir), reason: 'stale=$stale');
      }
    });

    test('preserves user-selected custom public Android folder', () {
      const customDir = '/storage/emulated/0/Documents/SharedInbox';
      final resolved = PeerBoltEngineService.resolveEffectiveDownloadDir(
        savedDir: '$customDir/',
        defaultDir: publicAndroidDir,
        isAndroid: true,
        isMacOS: false,
      );
      expect(resolved, equals(customDir));
    });

    test('retains fallback when Android public storage permission is not yet granted', () {
      const privateDir =
          '/storage/emulated/0/Android/data/dev.peerbolt/files/PeerBolt';
      final resolved = PeerBoltEngineService.resolveEffectiveDownloadDir(
        savedDir: privateDir,
        defaultDir: privateDir,
        isAndroid: true,
        isMacOS: false,
      );
      expect(resolved, equals(privateDir));
    });

    test('still migrates stale macOS sandbox container path', () {
      const macPublic = '/Users/alice/Downloads/PeerBolt';
      const macContainer =
          '/Users/alice/Library/Containers/dev.peerbolt/Data/Downloads/PeerBolt';
      final resolved = PeerBoltEngineService.resolveEffectiveDownloadDir(
        savedDir: macContainer,
        defaultDir: macPublic,
        isAndroid: false,
        isMacOS: true,
      );
      expect(resolved, equals(macPublic));
    });
  });
}
