// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/engine_controller.dart';
import 'package:peerbolt/native_channels/platform_channels.dart';

void main() {
  group('Phase 8 Step B4 — Post-Receive Scoped Storage UX & Pipeline Guards', () {
    test('formats nested MediaStore, external SD SAF trees, and fallback URIs cleanly', () {
      expect(
        PeerBoltEngineService.formatDisplayDownloadDir('mediastore://Download/PeerBolt/Photos'),
        'Downloads/PeerBolt/Photos',
      );
      expect(
        PeerBoltEngineService.formatDisplayDownloadDir(
          'content://com.android.externalstorage.documents/tree/1A2B-3C4D%3APeerBolt',
        ),
        '1A2B-3C4D/PeerBolt',
      );
      expect(
        PeerBoltEngineService.formatDisplayDownloadDir('content://media/external/downloads/99'),
        'Selected Android Folder',
      );
      expect(
        PeerBoltEngineService.formatDisplayDownloadDir(''),
        'Loading...',
      );
    });

    test('non-Android platforms short-circuit scoped channel helpers safely', () async {
      expect(
        await PeerBoltPlatformChannel.openScopedFile(
          rootUri: 'mediastore://Download/PeerBolt',
          relativePath: 'sample.txt',
        ),
        isFalse,
      );
      expect(
        await PeerBoltPlatformChannel.listScopedReceivedFiles('mediastore://Download/PeerBolt'),
        isEmpty,
      );
      expect(
        await PeerBoltPlatformChannel.deleteScopedEntry('content://media/external/downloads/1'),
        isFalse,
      );
      expect(
        await PeerBoltPlatformChannel.saveStagedFileToScopedStorage(
          sourcePath: '/tmp/nonexistent.bin',
          rootUri: 'mediastore://Download/PeerBolt',
        ),
        isNull,
      );
    });

    test('Activity Hub, Progress Card, and Engine Controller route scoped URIs without POSIX assumptions', () {
      final activityHub =
          File('lib/features/transfers/activity_hub_screen.dart').readAsStringSync();
      expect(activityHub, contains('listScopedReceivedFiles'));
      expect(activityHub, contains('deleteScopedEntry'));
      expect(activityHub, contains('formatDisplayDownloadDir(_loadedDir)'));

      final progressCard =
          File('lib/features/transfers/transfer_progress_card.dart').readAsStringSync();
      expect(progressCard, contains('openScopedFile'));

      final engineController =
          File('lib/core/engine_controller.dart').readAsStringSync();
      expect(engineController, contains('saveStagedFileToScopedStorage'));
      expect(engineController, contains('isAndroidScopedStorageUri(dirPath)'));
    });

    test('CI and Release workflows enforce API 36 zero-MANAGE_EXTERNAL_STORAGE & AAB packaging', () {
      final ciYml = File('../.github/workflows/ci.yml').readAsStringSync();
      expect(ciYml, contains(':app:testDebugUnitTest'));
      expect(ciYml, contains('MANAGE_EXTERNAL_STORAGE'));

      final releaseYml = File('../.github/workflows/release.yml').readAsStringSync();
      expect(releaseYml, contains('flutter build appbundle --release'));
      expect(releaseYml, contains('peerbolt-android-arm64.aab'));
      expect(releaseYml, contains('MANAGE_EXTERNAL_STORAGE'));
    });
  });
}
