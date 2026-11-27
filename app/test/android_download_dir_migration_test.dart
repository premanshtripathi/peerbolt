import 'package:flutter_test/flutter_test.dart';
import 'package:secureshare/core/engine_controller.dart';

void main() {
  const publicAndroidDir = '/storage/emulated/0/Download/SecureShare';

  group('Android default receive folder migration', () {
    test('detects all Android app-private and cache fallback paths', () {
      expect(
        SecureShareEngineService.isAndroidAppPrivatePath(
          '/storage/emulated/0/Android/data/dev.secureshare/files/SecureShare',
        ),
        isTrue,
      );
      expect(
        SecureShareEngineService.isAndroidAppPrivatePath(
          '/data/user/0/dev.secureshare/app_flutter/SecureShare',
        ),
        isTrue,
      );
      expect(
        SecureShareEngineService.isAndroidAppPrivatePath(
          '/data/data/dev.secureshare/app_flutter/SecureShare',
        ),
        isTrue,
      );
      expect(
        SecureShareEngineService.isAndroidAppPrivatePath(
          '/data/user/0/dev.secureshare/cache/SecureShareReceived',
        ),
        isTrue,
      );
      expect(
        SecureShareEngineService.isAndroidAppPrivatePath(publicAndroidDir),
        isFalse,
      );
      expect(
        SecureShareEngineService.isAndroidAppPrivatePath(
          '/storage/emulated/0/Documents/MyTransfers',
        ),
        isFalse,
      );
    });

    test('migrates stale Android app-private paths to public Downloads/SecureShare', () {
      for (final stale in const [
        '/storage/emulated/0/Android/data/dev.secureshare/files/SecureShare',
        '/data/user/0/dev.secureshare/app_flutter/SecureShare',
        '/data/data/dev.secureshare/app_flutter/SecureShare',
        '/data/user/0/dev.secureshare/cache/SecureShareReceived',
        '',
      ]) {
        final resolved = SecureShareEngineService.resolveEffectiveDownloadDir(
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
      final resolved = SecureShareEngineService.resolveEffectiveDownloadDir(
        savedDir: '$customDir/',
        defaultDir: publicAndroidDir,
        isAndroid: true,
        isMacOS: false,
      );
      expect(resolved, equals(customDir));
    });

    test('retains fallback when Android public storage permission is not yet granted', () {
      const privateDir =
          '/storage/emulated/0/Android/data/dev.secureshare/files/SecureShare';
      final resolved = SecureShareEngineService.resolveEffectiveDownloadDir(
        savedDir: privateDir,
        defaultDir: privateDir,
        isAndroid: true,
        isMacOS: false,
      );
      expect(resolved, equals(privateDir));
    });

    test('still migrates stale macOS sandbox container path', () {
      const macPublic = '/Users/alice/Downloads/SecureShare';
      const macContainer =
          '/Users/alice/Library/Containers/dev.secureshare/Data/Downloads/SecureShare';
      final resolved = SecureShareEngineService.resolveEffectiveDownloadDir(
        savedDir: macContainer,
        defaultDir: macPublic,
        isAndroid: false,
        isMacOS: true,
      );
      expect(resolved, equals(macPublic));
    });
  });
}
