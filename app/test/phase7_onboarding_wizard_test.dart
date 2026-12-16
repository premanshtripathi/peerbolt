// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/features/onboarding/onboarding_wizard_screen.dart';

void main() {
  group('#42b First-Run Permission Onboarding Wizard', () {
    test('OEM battery guidance tailors instructions by manufacturer', () {
      expect(oemBatteryGuidanceForManufacturer('Xiaomi'), contains('HyperOS'));
      expect(oemBatteryGuidanceForManufacturer('samsung'), contains('One UI'));
      expect(oemBatteryGuidanceForManufacturer('OnePlus'), contains('ColorOS'));
      expect(oemBatteryGuidanceForManufacturer('Google'), contains('Unrestricted'));
    });

    testWidgets('Android 4-step wizard walks Notifications, Storage, Nearby Wi-Fi & OEM battery and keeps Camera JIT', (tester) async {
      var notifGranted = false;
      var storageGranted = false;
      var nearbyGranted = false;
      var batteryOpened = false;
      String? completedName;
      bool? completedSkipped;

      final adapter = OnboardingPlatformAdapter(
        isAndroid: true,
        isLinux: false,
        isWindows: false,
        isMacOS: false,
        loadStatus: () async => OnboardingStatusSnapshot(
          notificationsGranted: notifGranted,
          storageGranted: storageGranted,
          nearbyWifiGranted: nearbyGranted,
          batteryUnrestricted: false,
          manufacturer: 'Xiaomi',
        ),
        requestNotifications: () async {
          notifGranted = true;
          return true;
        },
        requestStorage: () async {
          storageGranted = true;
          return true;
        },
        requestNearbyWifi: () async {
          nearbyGranted = true;
          return true;
        },
        openBatterySettings: () async {
          batteryOpened = true;
          return true;
        },
        pickReceiveFolder: () async => null,
        checkWindowsFirewall: () async => true,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: OnboardingWizardScreen(
            initialDeviceName: 'Pixel 9',
            initialDownloadDir: '/storage/emulated/0/Android/data/in.premansh.peerbolt/files/PeerBolt',
            adapter: adapter,
            onRefreshAndroidDownloadDir: () async => '/storage/emulated/0/Download/PeerBolt',
            onComplete: ({required deviceName, required skipped}) async {
              completedName = deviceName;
              completedSkipped = skipped;
            },
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Step 1: Welcome + Camera JIT notice
      expect(find.text('Quick Setup (1/4)'), findsOneWidget);
      expect(find.textContaining('Camera access is never requested up front'), findsOneWidget);
      await tester.enterText(find.byType(TextField), 'My Phone');
      await tester.tap(find.text('Next'));
      await tester.pumpAndSettle();

      // Step 2: Storage & Receive Folder
      expect(find.text('Quick Setup (2/4)'), findsOneWidget);
      await tester.tap(find.text('Allow Public Downloads Access'));
      await tester.pumpAndSettle();
      expect(find.text('Public Downloads Ready'), findsOneWidget);
      expect(find.text('/storage/emulated/0/Download/PeerBolt'), findsOneWidget);
      await tester.tap(find.text('Next'));
      await tester.pumpAndSettle();

      // Step 3: Notifications
      expect(find.text('Quick Setup (3/4)'), findsOneWidget);
      expect(find.text('Not allowed'), findsOneWidget);
      await tester.tap(find.text('Allow Notifications'));
      await tester.pumpAndSettle();
      expect(find.text('Allowed'), findsOneWidget);
      await tester.tap(find.text('Next'));
      await tester.pumpAndSettle();

      // Step 4: Nearby Wi-Fi + OEM Battery
      expect(find.text('Quick Setup (4/4)'), findsOneWidget);
      expect(find.textContaining('Xiaomi / HyperOS / MIUI'), findsOneWidget);
      await tester.tap(find.text('Allow Nearby Wi-Fi'));
      await tester.pumpAndSettle();
      expect(find.text('Nearby Wi-Fi Enabled'), findsOneWidget);

      await tester.ensureVisible(find.text('Open Battery Settings'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Open Battery Settings'));
      await tester.pumpAndSettle();
      expect(batteryOpened, isTrue);

      await tester.tap(find.text('Start Sending'));
      await tester.pumpAndSettle();
      expect(completedName, 'My Phone');
      expect(completedSkipped, isFalse);
    });

    testWidgets('Desktop 3-step wizard supports Skip for now and folder picker', (tester) async {
      bool? completedSkipped;

      final adapter = OnboardingPlatformAdapter(
        isAndroid: false,
        isLinux: true,
        isWindows: false,
        isMacOS: false,
        loadStatus: () async => const OnboardingStatusSnapshot(
          notificationsGranted: true,
          storageGranted: true,
          nearbyWifiGranted: true,
          batteryUnrestricted: true,
        ),
        requestNotifications: () async => true,
        requestStorage: () async => true,
        requestNearbyWifi: () async => true,
        openBatterySettings: () async => false,
        pickReceiveFolder: () async => '/home/user/Shared',
        checkWindowsFirewall: () async => true,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: OnboardingWizardScreen(
            initialDeviceName: 'Ubuntu Laptop',
            initialDownloadDir: '/home/user/Downloads/PeerBolt',
            adapter: adapter,
            onComplete: ({required deviceName, required skipped}) async {
              completedSkipped = skipped;
            },
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Quick Setup (1/3)'), findsOneWidget);
      await tester.tap(find.text('Next'));
      await tester.pumpAndSettle();

      expect(find.text('Quick Setup (2/3)'), findsOneWidget);
      await tester.tap(find.text('Choose Folder…'));
      await tester.pumpAndSettle();
      expect(find.text('/home/user/Shared'), findsOneWidget);

      await tester.tap(find.text('Skip for now'));
      await tester.pumpAndSettle();
      expect(completedSkipped, isTrue);
    });
  });
}
