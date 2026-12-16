// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:peerbolt/core/brand_config.dart';
import 'package:peerbolt/features/settings/settings_diagnostics_screen.dart';

void main() {
  group('#42 BrandConfig & Governance UI', () {
    test('BrandConfig exposes PeerBolt identity and URLs', () {
      expect(BrandConfig.appName, 'PeerBolt');
      expect(BrandConfig.siteDomain, 'peerbolt.premansh.in');
      expect(BrandConfig.websiteUrl, 'https://peerbolt.premansh.in');
      expect(BrandConfig.downloadsUrl, 'https://peerbolt.premansh.in/downloads');
      expect(BrandConfig.privacyPolicyUrl, 'https://peerbolt.premansh.in/privacy');
    });

    testWidgets('ShareAppLinkDialog renders QR code and downloads URL', (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Builder(
              builder: (context) => ElevatedButton(
                onPressed: () => showShareAppLinkDialog(context),
                child: const Text('Open Share QR'),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Share QR'));
      await tester.pumpAndSettle();

      expect(find.text('Share PeerBolt'), findsOneWidget);
      expect(find.byType(QrImageView), findsOneWidget);
      expect(find.text('https://peerbolt.premansh.in/downloads'), findsOneWidget);
      expect(find.text('Copy Link'), findsOneWidget);

      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      expect(find.byType(ShareAppLinkDialog), findsNothing);
    });

    testWidgets('showAppLicensesPage opens LicensePage with PeerBolt metadata', (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Builder(
              builder: (context) => ElevatedButton(
                onPressed: () => showAppLicensesPage(context),
                child: const Text('Open Licenses'),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Licenses'));
      await tester.pumpAndSettle();

      expect(find.byType(LicensePage), findsOneWidget);
      expect(find.text('PeerBolt'), findsWidgets);
      expect(find.text(BrandConfig.appVersion), findsWidgets);
    });
  });
}
