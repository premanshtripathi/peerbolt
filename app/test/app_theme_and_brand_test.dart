// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/app_theme.dart';

void main() {
  test('buildPeerBoltTheme attaches PeerBoltPalette for both Light and Dark modes', () {
    final light = buildPeerBoltTheme(Brightness.light);
    final dark = buildPeerBoltTheme(Brightness.dark);

    expect(light.useMaterial3, isTrue);
    expect(dark.useMaterial3, isTrue);
    expect(light.extension<PeerBoltPalette>(), equals(PeerBoltPalette.light));
    expect(dark.extension<PeerBoltPalette>(), equals(PeerBoltPalette.dark));
    expect(light.scaffoldBackgroundColor, equals(PeerBoltPalette.light.canvas));
    expect(dark.scaffoldBackgroundColor, equals(PeerBoltPalette.dark.canvas));
  });

  testWidgets('PeerBoltBrandMark renders cleanly across Light and Dark themes', (tester) async {
    for (final brightness in [Brightness.light, Brightness.dark]) {
      await tester.pumpWidget(
        MaterialApp(
          theme: buildPeerBoltTheme(brightness),
          home: const Scaffold(
            body: Center(
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  PeerBoltBrandMark(size: 18),
                  SizedBox(width: 8),
                  PeerBoltBrandMark(size: 32),
                  SizedBox(width: 8),
                  PeerBoltBrandMark(size: 64),
                ],
              ),
            ),
          ),
        ),
      );
      expect(find.byType(PeerBoltBrandMark), findsNWidgets(3));
    }
  });
}
