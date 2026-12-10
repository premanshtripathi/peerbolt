// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:secureshare/core/brand_config.dart';
import 'package:secureshare/features/settings/settings_diagnostics_screen.dart';

void main() {
  group('#42 BrandConfig & Governance UI', () {
    test('BrandConfig exposes Straight Send identity and URLs', () {
      expect(BrandConfig.appName, 'Straight Send');
      expect(BrandConfig.siteDomain, 'straightsend.premansh.in');
      expect(BrandConfig.websiteUrl, 'https://straightsend.premansh.in');
      expect(BrandConfig.downloadsUrl, 'https://straightsend.premansh.in/downloads');
      expect(BrandConfig.privacyPolicyUrl, 'https://straightsend.premansh.in/privacy');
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

      expect(find.text('Share Straight Send'), findsOneWidget);
      expect(find.byType(QrImageView), findsOneWidget);
      expect(find.text('https://straightsend.premansh.in/downloads'), findsOneWidget);
      expect(find.text('Copy Link'), findsOneWidget);

      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      expect(find.byType(ShareAppLinkDialog), findsNothing);
    });

    testWidgets('showAppLicensesPage opens LicensePage with Straight Send metadata', (tester) async {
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
      expect(find.text('Straight Send'), findsWidgets);
      expect(find.text(BrandConfig.appVersion), findsWidgets);
    });
  });
}
