// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/app_theme.dart';
import 'package:peerbolt/l10n/l10n.dart';

double _contrastRatio(Color fg, Color bg) {
  final solidBg = bg.a < 1.0 ? Color.alphaBlend(bg, Colors.white) : bg;
  final solidFg = fg.a < 1.0 ? Color.alphaBlend(fg, solidBg) : fg;
  final l1 = solidFg.computeLuminance();
  final l2 = solidBg.computeLuminance();
  final lighter = l1 > l2 ? l1 : l2;
  final darker = l1 > l2 ? l2 : l1;
  return (lighter + 0.05) / (darker + 0.05);
}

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

  test('resolveAppThemeMode & normalizeThemeId map all 12 presets safely', () {
    expect(resolveAppThemeMode('system'), ThemeMode.system);
    expect(resolveAppThemeMode('light'), ThemeMode.light);
    expect(resolveAppThemeMode('DARK'), ThemeMode.dark);
    expect(resolveAppThemeMode('liquid_prism'), ThemeMode.dark);
    expect(resolveAppThemeMode('aurora_frost'), ThemeMode.light);
    expect(resolveAppThemeMode('pop_brutalist'), ThemeMode.light);
    expect(resolveAppThemeMode('synthwave_volt'), ThemeMode.dark);
    expect(resolveAppThemeMode('unexpected'), ThemeMode.system);

    for (final preset in PeerBoltThemePreset.values) {
      expect(normalizeThemeId(preset.id), equals(preset.id));
      expect(normalizeThemeId(preset.id.toUpperCase()), equals(preset.id));
    }
    expect(normalizeThemeId('bogus_theme'), equals('system'));
    expect(normalizeThemeId(null), equals('system'));
  });

  test('every one of the 12 themes passes WCAG AA contrast and smooth lerp checks', () {
    expect(PeerBoltThemePreset.values.length, equals(12));

    for (final preset in PeerBoltThemePreset.values) {
      for (final platformBrightness in [Brightness.light, Brightness.dark]) {
        if (preset != PeerBoltThemePreset.system &&
            platformBrightness == Brightness.dark) {
          continue;
        }
        final theme = buildPeerBoltThemeForPreset(
          preset,
          platformBrightness: platformBrightness,
        );
        final cs = theme.colorScheme;
        final pb = theme.extension<PeerBoltPalette>()!;
        final blendedCard = Color.alphaBlend(pb.cardSurface, pb.canvas);

        expect(
          _contrastRatio(cs.onSurface, pb.canvas),
          greaterThanOrEqualTo(4.5),
          reason: '${preset.id} onSurface vs canvas',
        );
        expect(
          _contrastRatio(cs.onSurface, blendedCard),
          greaterThanOrEqualTo(4.5),
          reason: '${preset.id} onSurface vs cardSurface',
        );
        expect(
          _contrastRatio(cs.onSurfaceVariant, blendedCard),
          greaterThanOrEqualTo(4.5),
          reason: '${preset.id} onSurfaceVariant vs cardSurface',
        );
        expect(
          _contrastRatio(cs.onPrimary, cs.primary),
          greaterThanOrEqualTo(4.5),
          reason: '${preset.id} onPrimary vs primary',
        );
        expect(
          _contrastRatio(cs.onPrimaryContainer, cs.primaryContainer),
          greaterThanOrEqualTo(4.5),
          reason: '${preset.id} onPrimaryContainer vs primaryContainer',
        );
        expect(
          _contrastRatio(cs.onSecondary, cs.secondary),
          greaterThanOrEqualTo(4.5),
          reason: '${preset.id} onSecondary vs secondary',
        );
        expect(
          _contrastRatio(cs.onSecondaryContainer, cs.secondaryContainer),
          greaterThanOrEqualTo(4.5),
          reason: '${preset.id} onSecondaryContainer vs secondaryContainer',
        );

        final lerped = pb.lerp(PeerBoltPalette.synthwaveVolt, 0.5);
        expect(lerped.backdropColors.length, equals(3));
      }
    }
  });

  testWidgets('pbResponsiveHorizontalPadding adapts from mobile to wide desktop', (tester) async {
    double? narrowPad;
    double? widePad;

    await tester.pumpWidget(
      MaterialApp(
        home: MediaQuery(
          data: const MediaQueryData(size: Size(360, 800)),
          child: Builder(
            builder: (ctx) {
              narrowPad = pbResponsiveHorizontalPadding(ctx, maxContentWidth: 860, minPadding: 16);
              return const SizedBox.shrink();
            },
          ),
        ),
      ),
    );
    expect(narrowPad, 16.0);

    await tester.pumpWidget(
      MaterialApp(
        home: MediaQuery(
          data: const MediaQueryData(size: Size(1440, 900)),
          child: Builder(
            builder: (ctx) {
              widePad = pbResponsiveHorizontalPadding(ctx, maxContentWidth: 860, minPadding: 16);
              return const SizedBox.shrink();
            },
          ),
        ),
      ),
    );
    expect(widePad, greaterThan(100.0));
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

  testWidgets('PeerBoltThemeGallery renders all 12 themes without overflow at 320px/2.0x HI and 1440px EN', (tester) async {
    String? picked;

    tester.view.physicalSize = const Size(320, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('hi'),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        theme: buildPeerBoltThemeForPreset(PeerBoltThemePreset.liquidPrism),
        home: MediaQuery(
          data: const MediaQueryData(
            size: Size(320, 900),
            textScaler: TextScaler.linear(2.0),
          ),
          child: Scaffold(
            body: SingleChildScrollView(
              padding: const EdgeInsets.all(12),
              child: PeerBoltThemeGallery(
                selectedThemeId: 'liquid_prism',
                onSelect: (id) => picked = id,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.byType(PeerBoltBrandMark), findsNWidgets(12));

    tester.view.physicalSize = const Size(1440, 900);
    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('en'),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        theme: buildPeerBoltThemeForPreset(PeerBoltThemePreset.popBrutalist),
        home: Scaffold(
          body: Stack(
            children: [
              const Positioned.fill(child: PeerBoltAmbientBackdrop()),
              SingleChildScrollView(
                padding: const EdgeInsets.all(24),
                child: Column(
                  children: [
                    const PeerBoltSurface(
                      padding: EdgeInsets.all(16),
                      enableBlur: true,
                      child: Text('Surface Preview'),
                    ),
                    const SizedBox(height: 16),
                    PeerBoltThemeGallery(
                      selectedThemeId: 'pop_brutalist',
                      onSelect: (id) => picked = id,
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    await tester.tap(find.text('Synthwave Volt'));
    await tester.pump();
    expect(picked, equals('synthwave_volt'));
  });

  testWidgets('PeerBoltDropdownButton clears pointer focus after select and cancel', (tester) async {
    String selected = 'system';

    await tester.pumpWidget(
      MaterialApp(
        theme: buildPeerBoltThemeForPreset(PeerBoltThemePreset.liquidPrism),
        home: Scaffold(
          body: StatefulBuilder(
            builder: (ctx, setState) => Center(
              child: PeerBoltDropdownButton<String>(
                value: selected,
                underline: const SizedBox.shrink(),
                items: const [
                  DropdownMenuItem(value: 'system', child: Text('System Default')),
                  DropdownMenuItem(value: 'en', child: Text('English')),
                  DropdownMenuItem(value: 'hi', child: Text('Hindi')),
                ],
                onChanged: (val) {
                  if (val != null) setState(() => selected = val);
                },
              ),
            ),
          ),
        ),
      ),
    );

    // 1. Pointer tap -> select new item -> focus must not remain stuck.
    await tester.tap(find.byType(PeerBoltDropdownButton<String>));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Hindi').last);
    await tester.pumpAndSettle();

    expect(selected, equals('hi'));
    expect(
      FocusManager.instance.primaryFocus?.debugLabel,
      isNot(equals('PeerBoltDropdownButton')),
    );

    // 2. Pointer tap -> dismiss by tapping outside -> focus must still clear.
    await tester.tap(find.byType(PeerBoltDropdownButton<String>));
    await tester.pumpAndSettle();
    await tester.tapAt(const Offset(5, 5));
    await tester.pumpAndSettle();

    expect(
      FocusManager.instance.primaryFocus?.debugLabel,
      isNot(equals('PeerBoltDropdownButton')),
    );
  });
}
