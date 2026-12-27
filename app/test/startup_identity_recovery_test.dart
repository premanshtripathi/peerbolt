// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/l10n/generated/app_localizations.dart';
import 'package:peerbolt/main.dart';

Widget _wrap(Widget home) => MaterialApp(
      localizationsDelegates: AppLocalizations.localizationsDelegates,
      supportedLocales: AppLocalizations.supportedLocales,
      home: home,
    );

void main() {
  testWidgets('KEYWRAP_TAG_MISMATCH offers confirmed Reset Device Identity', (tester) async {
    var resetCalls = 0;
    await tester.pumpWidget(_wrap(
      EngineStartupErrorScreen(
        errorMessage: 'FfiCoreError(IDENTITY_KEYWRAP_REQUIRED: refused) [KEYWRAP_TAG_MISMATCH]',
        onRetry: () {},
        onResetIdentity: () => resetCalls++,
      ),
    ));

    expect(find.textContaining('no longer matches the OS secure keystore'), findsOneWidget);
    expect(find.text('Reset Device Identity'), findsOneWidget);

    // Cancel must not invoke reset
    await tester.ensureVisible(find.text('Reset Device Identity'));
    await tester.tap(find.text('Reset Device Identity'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(resetCalls, 0);

    // Confirm invokes reset once
    await tester.ensureVisible(find.text('Reset Device Identity'));
    await tester.tap(find.text('Reset Device Identity'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Reset Identity'));
    await tester.pumpAndSettle();
    expect(resetCalls, 1);
  });

  testWidgets('KEYWRAP_UNSUPPORTED_VERSION hides Reset Device Identity', (tester) async {
    await tester.pumpWidget(_wrap(
      EngineStartupErrorScreen(
        errorMessage: 'FfiCoreError(IDENTITY_KEYWRAP_REQUIRED: refused) [KEYWRAP_UNSUPPORTED_VERSION]',
        onRetry: () {},
        onResetIdentity: () {},
      ),
    ));

    expect(find.textContaining('newer format'), findsOneWidget);
    expect(find.text('Reset Device Identity'), findsNothing);
  });

  testWidgets('KEYWRAP_AUTH_REQUIRED guides unlock and hides Reset Device Identity', (tester) async {
    await tester.pumpWidget(_wrap(
      EngineStartupErrorScreen(
        errorMessage: 'FfiCoreError(IDENTITY_KEYWRAP_REQUIRED: refused) [KEYWRAP_AUTH_REQUIRED]',
        onRetry: () {},
        onResetIdentity: () {},
      ),
    ));

    expect(find.textContaining('PIN, password, pattern, or fingerprint'), findsOneWidget);
    expect(find.text('Reset Device Identity'), findsNothing);
  });
}
