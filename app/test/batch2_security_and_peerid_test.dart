// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/engine_controller.dart';
import 'package:peerbolt/l10n/generated/app_localizations.dart';
import 'package:peerbolt/main.dart';

void main() {
  test('formatShortPeerId formats 8+ hex chars as uppercase XXXX-YYYY', () {
    expect(
      PeerBoltEngineService.formatShortPeerId('a3f9c104deadbeef'),
      'A3F9-C104',
    );
    expect(
      PeerBoltEngineService.formatShortPeerId('  01ab23cd99  '),
      '01AB-23CD',
    );
    expect(PeerBoltEngineService.formatShortPeerId('abcd'), 'ABCD');
    expect(PeerBoltEngineService.formatShortPeerId(''), '');
  });

  test('FfiEngineConfig serializes and deserializes requireWrappedIdentity', () {
    const def = FfiEngineConfig();
    expect(def.requireWrappedIdentity, isFalse);
    expect(def.toJson().containsKey('require_wrapped_identity'), isFalse);

    const strict = FfiEngineConfig(
      deviceName: 'Linux Box',
      requireWrappedIdentity: true,
    );
    final json = strict.toJson();
    expect(json['require_wrapped_identity'], isTrue);
    final roundTrip = FfiEngineConfig.fromJson(json);
    expect(roundTrip.requireWrappedIdentity, isTrue);
  });

  testWidgets('EngineStartupErrorScreen shows keyring guidance and triggers retry',
      (tester) async {
    var retried = 0;
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: EngineStartupErrorScreen(
          errorMessage: 'IDENTITY_KEYWRAP_REQUIRED: OS keyring locked',
          onRetry: () => retried++,
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('Secure Keyring Required'), findsOneWidget);
    expect(find.text('Retry'), findsOneWidget);

    await tester.tap(find.text('Retry'));
    await tester.pump();
    expect(retried, 1);
  });
}
