// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/features/onboarding/onboarding_wizard_screen.dart';
import 'package:peerbolt/l10n/generated/app_localizations_en.dart';
import 'package:peerbolt/l10n/generated/app_localizations_hi.dart';
import 'package:peerbolt/l10n/l10n.dart';

void main() {
  group('#42c Localisation & Narrow/Scaled Layout Safety', () {
    test('resolveAppLocale maps persisted settings codes cleanly', () {
      expect(resolveAppLocale('system'), isNull);
      expect(resolveAppLocale(''), isNull);
      expect(resolveAppLocale('en'), const Locale('en'));
      expect(resolveAppLocale('hi'), const Locale('hi'));
      expect(resolveAppLocale('HI'), const Locale('hi'));
    });

    test('English and Hindi localizations expose matching core labels', () {
      final en = AppLocalizationsEn();
      final hi = AppLocalizationsHi();
      expect(en.navNearby, 'Nearby');
      expect(hi.navNearby, 'आसपास');
      expect(en.navSettings, 'Settings');
      expect(hi.navSettings, 'सेटिंग्स');
      expect(hi.quickSetupTitle(1, 4), contains('1/4'));
      expect(hi.onboardingWelcomeTitle('PeerBolt'), contains('PeerBolt'));
    });

    testWidgets('OnboardingWizardScreen renders in Hindi without overflow at 320px width and 2.0x text scale', (tester) async {
      tester.view.physicalSize = const Size(320, 640);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final adapter = OnboardingPlatformAdapter(
        isAndroid: true,
        isLinux: false,
        isWindows: false,
        isMacOS: false,
        loadStatus: () async => const OnboardingStatusSnapshot(
          notificationsGranted: false,
          storageGranted: false,
          nearbyWifiGranted: false,
          batteryUnrestricted: false,
          manufacturer: 'Samsung',
        ),
        requestNotifications: () async => true,
        requestStorage: () async => true,
        requestNearbyWifi: () async => true,
        openBatterySettings: () async => true,
        pickReceiveFolder: () async => null,
        checkWindowsFirewall: () async => true,
      );

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('hi'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: AppLocalizations.supportedLocales,
          builder: (context, child) => MediaQuery(
            data: MediaQuery.of(context).copyWith(
              textScaler: const TextScaler.linear(2.0),
            ),
            child: child!,
          ),
          home: OnboardingWizardScreen(
            initialDeviceName: 'Pixel 9',
            initialDownloadDir: '/storage/emulated/0/Download/PeerBolt',
            adapter: adapter,
            onComplete: ({required deviceName, required skipped}) async {},
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('त्वरित सेटअप (1/4)'), findsOneWidget);
      expect(find.text('अभी छोड़ें'), findsOneWidget);
      expect(tester.takeException(), isNull);

      // Walk through all 4 Hindi steps at 320px width + 2.0x text scale
      for (var i = 0; i < 3; i++) {
        await tester.tap(find.text('आगे'));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
      }

      expect(find.text('भेजना शुरू करें'), findsOneWidget);
    });
  });
}
