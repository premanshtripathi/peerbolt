// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:io';

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/features/onboarding/onboarding_wizard_screen.dart';

void main() {
  group('Phase 8 Step B2 — Standardized FOSS & Android 16 Config Guards', () {
    test('default pubspec.yaml excludes proprietary mobile_scanner / ML Kit', () {
      final pubspec = File('pubspec.yaml').readAsStringSync();
      expect(pubspec.contains('mobile_scanner'), isFalse);
      expect(File('../tools/legacy_mlkit_scanner/qr_scanner_screen.mlkit.dart').existsSync(), isTrue);
      expect(File('../tools/toggle_legacy_mlkit_scanner.sh').existsSync(), isTrue);
    });

    test('standardized AndroidManifest.xml excludes MANAGE_EXTERNAL_STORAGE and registers QrScannerActivity', () {
      final manifest = File('android/app/src/main/AndroidManifest.xml').readAsStringSync();
      expect(manifest.contains('MANAGE_EXTERNAL_STORAGE'), isFalse);
      expect(manifest.contains('requestLegacyExternalStorage'), isFalse);
      expect(manifest.contains('android:name=".QrScannerActivity"'), isTrue);
      expect(manifest.contains('android.hardware.camera.any'), isTrue);
    });

    test('build.gradle.kts targets Android 16 (API 36), pure-FOSS CameraX+ZXing, and preserves opt-in All Files flag', () {
      final gradle = File('android/app/build.gradle.kts').readAsStringSync();
      expect(gradle.contains('compileSdk = 36'), isTrue);
      expect(gradle.contains('targetSdk = 36'), isTrue);
      expect(gradle.contains('peerboltAllFilesAccess'), isTrue);
      expect(gradle.contains('requireReleaseSigning'), isTrue);
      expect(gradle.contains('androidx.camera:camera-core'), isTrue);
      expect(gradle.contains('com.google.zxing:core:3.5.4'), isTrue);
    });

    testWidgets('Android onboarding renders Scoped Storage ready state cleanly in standardized builds', (tester) async {
      final adapter = OnboardingPlatformAdapter(
        isAndroid: true,
        isLinux: false,
        isWindows: false,
        isMacOS: false,
        loadStatus: () async => const OnboardingStatusSnapshot(
          notificationsGranted: true,
          storageGranted: true,
          allFilesAccessBuildEnabled: false,
          nearbyWifiGranted: true,
          batteryUnrestricted: true,
        ),
        requestNotifications: () async => true,
        requestStorage: () async => false,
        requestNearbyWifi: () async => true,
        openBatterySettings: () async => true,
        pickReceiveFolder: () async =>
            'content://com.android.externalstorage.documents/tree/primary%3ADownload%2FPeerBolt',
        checkWindowsFirewall: () async => true,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: OnboardingWizardScreen(
            initialDeviceName: 'Pixel 10',
            initialDownloadDir: 'Downloads/PeerBolt',
            adapter: adapter,
            onComplete: ({required deviceName, required skipped}) async {},
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Advance to Step 2 (Storage)
      await tester.tap(find.text('Next'));
      await tester.pumpAndSettle();

      expect(find.text('Quick Setup (2/4)'), findsOneWidget);
      expect(find.text('Choose & Grant Receive Folder'), findsOneWidget);
      expect(find.text('Allow Public Downloads Access'), findsNothing);
      expect(find.text('Public Downloads Ready'), findsNothing);

      // Next is blocked until a SAF folder is granted
      await tester.tap(find.text('Next'));
      await tester.pumpAndSettle();
      expect(find.text('Quick Setup (2/4)'), findsOneWidget);

      // Grant SAF folder -> unlocks Next
      await tester.tap(find.text('Choose & Grant Receive Folder'));
      await tester.pumpAndSettle();
      expect(find.text('Change Receive Folder'), findsOneWidget);

      await tester.tap(find.text('Next'));
      await tester.pumpAndSettle();
      expect(find.text('Quick Setup (3/4)'), findsOneWidget);
    });
  });
}
