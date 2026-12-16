// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/features/settings/settings_diagnostics_screen.dart';
import 'package:peerbolt/features/transfers/send_receive_sheets.dart';
import 'package:peerbolt/l10n/l10n.dart';

void main() {
  group('#42c Responsive Sheets, Semantics & Hindi Layout Hardening', () {
    testWidgets('SAS pairing modal exposes spoken Semantics & renders cleanly in Hindi at 320px + 2.0x text scale', (tester) async {
      tester.view.physicalSize = const Size(320, 640);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final semanticsHandle = tester.ensureSemantics();
      try {

      const sasEvent = SasReadyEvent(
        session: 42,
        peerId: 'deadbeef01234567',
        peerName: 'Ubuntu Laptop',
        digits: '123456',
        words: ['alpha', 'bravo', 'charlie', 'delta'],
        keyChanged: false,
      );

      await tester.pumpWidget(
        ProviderScope(
          child: MaterialApp(
            locale: const Locale('hi'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: AppLocalizations.supportedLocales,
            builder: (context, child) => MediaQuery(
              data: MediaQuery.of(context).copyWith(
                textScaler: const TextScaler.linear(2.0),
              ),
              child: child!,
            ),
            home: Scaffold(
              body: Consumer(
                builder: (ctx, ref, _) => Center(
                  child: ElevatedButton(
                    onPressed: () => showSasPairingModal(ctx, ref, sasEvent),
                    child: const Text('Open SAS'),
                  ),
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open SAS'));
      await tester.pumpAndSettle();

      expect(tester.takeException(), isNull);
      expect(find.text('कनेक्शन सुरक्षा सत्यापित करें'), findsOneWidget);
      expect(find.text('कोड मेल खाते हैं (सत्यापित करें)'), findsOneWidget);
      expect(find.text('मेल नहीं खाता (10m ब्लॉक)'), findsOneWidget);

      expect(
        find.bySemanticsLabel(RegExp('पेयरिंग सुरक्षा कोड: 1 2 3 4 5 6')),
        findsOneWidget,
      );
      expect(
        find.bySemanticsLabel(
          RegExp('उच्च सुरक्षा शब्द: alpha bravo charlie delta'),
        ),
        findsOneWidget,
      );
      } finally {
        semanticsHandle.dispose();
      }
    });

    testWidgets('Incoming offer sheet renders cleanly in Hindi at 320px + 2.0x text scale', (tester) async {
      tester.view.physicalSize = const Size(320, 640);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      const offer = IncomingOfferEvent(
        session: 7,
        peerId: 'cafe0123456789ab',
        senderName: 'Pixel 9 Pro',
        roots: ['installer.exe'],
        totalBytes: 2048576,
        totalFiles: 1,
        totalDirs: 0,
        isFinal: true,
        hasExecutables: true,
        isClipboard: false,
      );

      await tester.pumpWidget(
        ProviderScope(
          child: MaterialApp(
            locale: const Locale('hi'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: AppLocalizations.supportedLocales,
            builder: (context, child) => MediaQuery(
              data: MediaQuery.of(context).copyWith(
                textScaler: const TextScaler.linear(2.0),
              ),
              child: child!,
            ),
            home: Scaffold(
              body: Consumer(
                builder: (ctx, ref, _) => Center(
                  child: ElevatedButton(
                    onPressed: () => showIncomingOfferSheet(ctx, ref, offer),
                    child: const Text('Open Offer'),
                  ),
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Offer'));
      await tester.pumpAndSettle();

      expect(tester.takeException(), isNull);
      expect(find.text('यदि फ़ाइल मौजूद हो:'), findsOneWidget);
      expect(find.text('स्वीकार करें'), findsOneWidget);
      expect(find.text('अस्वीकार करें'), findsOneWidget);
      expect(find.text('ब्लॉक करें'), findsOneWidget);
    });

    testWidgets('ShareAppLinkDialog renders cleanly at 320px + 2.0x text scale', (tester) async {
      tester.view.physicalSize = const Size(320, 640);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      await tester.pumpWidget(
        MaterialApp(
          builder: (context, child) => MediaQuery(
            data: MediaQuery.of(context).copyWith(
              textScaler: const TextScaler.linear(2.0),
            ),
            child: child!,
          ),
          home: const Scaffold(body: ShareAppLinkDialog()),
        ),
      );
      await tester.pumpAndSettle();

      expect(tester.takeException(), isNull);
    });
  });
}
