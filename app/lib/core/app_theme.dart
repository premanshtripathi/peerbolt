// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:ui' show ImageFilter, lerpDouble;
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import '../l10n/l10n.dart';

/// Distinct surface material treatments rendered across PeerBolt's themes.
enum PeerBoltMaterialStyle {
  clean,
  liquidGlass,
  glassmorphism,
  frutigerAero,
  iridescent,
  neonBloom,
  claymorphism,
  neoBrutalist,
  neumorphism,
}

/// 12 persisted theme presets (System + Clean Light/Dark + 9 exotic material themes).
enum PeerBoltThemePreset {
  system('system', null, PeerBoltMaterialStyle.clean),
  light('light', Brightness.light, PeerBoltMaterialStyle.clean),
  dark('dark', Brightness.dark, PeerBoltMaterialStyle.clean),
  liquidPrism('liquid_prism', Brightness.dark, PeerBoltMaterialStyle.liquidGlass),
  auroraFrost('aurora_frost', Brightness.light, PeerBoltMaterialStyle.glassmorphism),
  frutigerAero('frutiger_aero', Brightness.light, PeerBoltMaterialStyle.frutigerAero),
  holoChrome('holo_chrome', Brightness.dark, PeerBoltMaterialStyle.iridescent),
  synthwaveVolt('synthwave_volt', Brightness.dark, PeerBoltMaterialStyle.neonBloom),
  bioAbyss('bio_abyss', Brightness.dark, PeerBoltMaterialStyle.liquidGlass),
  sunsetClay('sunset_clay', Brightness.light, PeerBoltMaterialStyle.claymorphism),
  popBrutalist('pop_brutalist', Brightness.light, PeerBoltMaterialStyle.neoBrutalist),
  lavenderSoft('lavender_soft', Brightness.light, PeerBoltMaterialStyle.neumorphism);

  final String id;
  final Brightness? fixedBrightness;
  final PeerBoltMaterialStyle style;

  const PeerBoltThemePreset(this.id, this.fixedBrightness, this.style);
}

/// Normalizes any persisted theme ID safely (backward-compatible with system/light/dark).
String normalizeThemeId(String? raw) => resolveThemePreset(raw).id;

/// Resolves a persisted theme code into a [PeerBoltThemePreset].
PeerBoltThemePreset resolveThemePreset(String? code) {
  final clean = code?.trim().toLowerCase() ?? '';
  for (final preset in PeerBoltThemePreset.values) {
    if (preset.id == clean) return preset;
  }
  return PeerBoltThemePreset.system;
}

/// Resolves persisted `themeMode` preference into Flutter's [ThemeMode].
ThemeMode resolveAppThemeMode(String code) {
  final preset = resolveThemePreset(code);
  return switch (preset.fixedBrightness) {
    Brightness.light => ThemeMode.light,
    Brightness.dark => ThemeMode.dark,
    null => ThemeMode.system,
  };
}

/// Semantic color and surface material tokens for each PeerBolt theme.
@immutable
class PeerBoltPalette extends ThemeExtension<PeerBoltPalette> {
  final PeerBoltMaterialStyle materialStyle;
  final Color brandStart;
  final Color brandMid;
  final Color brandEnd;
  final Color canvas;
  final Color appBarSurface;
  final Color navSurface;
  final Color cardSurface;
  final Color borderSubtle;
  final Color specularHighlight;
  final Color cardShadowColor;
  final List<Color> backdropColors;
  final double cardRadius;
  final double cardBorderWidth;
  final Color primary;
  final Color onPrimary;
  final Color primaryContainer;
  final Color onPrimaryContainer;
  final Color secondary;
  final Color onSecondary;
  final Color secondaryContainer;
  final Color onSecondaryContainer;
  final Color onSurface;
  final Color onSurfaceVariant;
  final Color success;
  final Color successSoft;
  final Color warning;
  final Color warningSoft;
  final Color info;
  final Color infoSoft;
  final Color error;

  const PeerBoltPalette({
    required this.materialStyle,
    required this.brandStart,
    required this.brandMid,
    required this.brandEnd,
    required this.canvas,
    required this.appBarSurface,
    required this.navSurface,
    required this.cardSurface,
    required this.borderSubtle,
    required this.specularHighlight,
    required this.cardShadowColor,
    required this.backdropColors,
    required this.cardRadius,
    required this.cardBorderWidth,
    required this.primary,
    required this.onPrimary,
    required this.primaryContainer,
    required this.onPrimaryContainer,
    required this.secondary,
    required this.onSecondary,
    required this.secondaryContainer,
    required this.onSecondaryContainer,
    required this.onSurface,
    required this.onSurfaceVariant,
    required this.success,
    required this.successSoft,
    required this.warning,
    required this.warningSoft,
    required this.info,
    required this.infoSoft,
    required this.error,
  });

  bool get hasAmbientBackdrop => materialStyle != PeerBoltMaterialStyle.clean;

  bool get usesGlassBlur =>
      materialStyle == PeerBoltMaterialStyle.liquidGlass ||
      materialStyle == PeerBoltMaterialStyle.glassmorphism;

  LinearGradient get brandGradient => LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: [brandStart, brandMid, brandEnd],
        stops: const [0.0, 0.55, 1.0],
      );

  static const PeerBoltPalette light = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.clean,
    brandStart: Color(0xFF0D47A1),
    brandMid: Color(0xFF1976D2),
    brandEnd: Color(0xFF00ACC1),
    canvas: Color(0xFFF3F6FA),
    appBarSurface: Color(0xFFF3F6FA),
    navSurface: Color(0xFFFAFBFD),
    cardSurface: Color(0xFFFFFFFF),
    borderSubtle: Color(0xFFDCE5F0),
    specularHighlight: Color(0x00FFFFFF),
    cardShadowColor: Color(0x140F172A),
    backdropColors: [Color(0xFFF3F6FA), Color(0xFFE8F1FC), Color(0xFFE0F7FA)],
    cardRadius: 16,
    cardBorderWidth: 1.0,
    primary: Color(0xFF1565C0),
    onPrimary: Color(0xFFFFFFFF),
    primaryContainer: Color(0xFFE0EEFF),
    onPrimaryContainer: Color(0xFF0B3A75),
    secondary: Color(0xFF007B8A),
    onSecondary: Color(0xFFFFFFFF),
    secondaryContainer: Color(0xFFDDF4F7),
    onSecondaryContainer: Color(0xFF004F58),
    onSurface: Color(0xFF0F172A),
    onSurfaceVariant: Color(0xFF475569),
    success: Color(0xFF15803D),
    successSoft: Color(0xFFE7F6EC),
    warning: Color(0xFFB45309),
    warningSoft: Color(0xFFFEF3C7),
    info: Color(0xFF0284C7),
    infoSoft: Color(0xFFE0F2FE),
    error: Color(0xFFDC2626),
  );

  static const PeerBoltPalette dark = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.clean,
    brandStart: Color(0xFF1565C0),
    brandMid: Color(0xFF2196F3),
    brandEnd: Color(0xFF26C6DA),
    canvas: Color(0xFF0B1018),
    appBarSurface: Color(0xFF0B1018),
    navSurface: Color(0xFF0F1622),
    cardSurface: Color(0xFF121B28),
    borderSubtle: Color(0xFF223044),
    specularHighlight: Color(0x00FFFFFF),
    cardShadowColor: Color(0x52000000),
    backdropColors: [Color(0xFF0B1018), Color(0xFF122138), Color(0xFF0E2938)],
    cardRadius: 16,
    cardBorderWidth: 1.0,
    primary: Color(0xFF58A6FF),
    onPrimary: Color(0xFF061B33),
    primaryContainer: Color(0xFF132F4C),
    onPrimaryContainer: Color(0xFFCFE4FF),
    secondary: Color(0xFF26C6DA),
    onSecondary: Color(0xFF042228),
    secondaryContainer: Color(0xFF103039),
    onSecondaryContainer: Color(0xFFB5EEF5),
    onSurface: Color(0xFFE8EFFA),
    onSurfaceVariant: Color(0xFF9FB0C8),
    success: Color(0xFF4ADE80),
    successSoft: Color(0xFF122C20),
    warning: Color(0xFFFBBF24),
    warningSoft: Color(0xFF2D2310),
    info: Color(0xFF38BDF8),
    infoSoft: Color(0xFF102736),
    error: Color(0xFFF87171),
  );

  static const PeerBoltPalette liquidPrism = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.liquidGlass,
    brandStart: Color(0xFF38BDF8),
    brandMid: Color(0xFF6366F1),
    brandEnd: Color(0xFFC084FC),
    canvas: Color(0xFF070B1A),
    appBarSurface: Color(0xBD091026),
    navSurface: Color(0xB80B132B),
    cardSurface: Color(0xB8111C38),
    borderSubtle: Color(0x527DD3FC),
    specularHighlight: Color(0x40FFFFFF),
    cardShadowColor: Color(0x66020617),
    backdropColors: [Color(0xFF2563EB), Color(0xFF06B6D4), Color(0xFF7C3AED)],
    cardRadius: 20,
    cardBorderWidth: 1.2,
    primary: Color(0xFF38BDF8),
    onPrimary: Color(0xFF031B2E),
    primaryContainer: Color(0xFF123357),
    onPrimaryContainer: Color(0xFFD4EEFF),
    secondary: Color(0xFFA78BFA),
    onSecondary: Color(0xFF190B36),
    secondaryContainer: Color(0xFF261C4D),
    onSecondaryContainer: Color(0xFFE5DBFF),
    onSurface: Color(0xFFF0F6FF),
    onSurfaceVariant: Color(0xFFB3C4E3),
    success: Color(0xFF34D399),
    successSoft: Color(0xCC0D2E27),
    warning: Color(0xFFFBBF24),
    warningSoft: Color(0xCC2E2311),
    info: Color(0xFF38BDF8),
    infoSoft: Color(0xCC0D2B42),
    error: Color(0xFFFB7185),
  );

  static const PeerBoltPalette auroraFrost = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.glassmorphism,
    brandStart: Color(0xFF2563EB),
    brandMid: Color(0xFF7C3AED),
    brandEnd: Color(0xFFEC4899),
    canvas: Color(0xFFEEF3FF),
    appBarSurface: Color(0xC7EEF3FF),
    navSurface: Color(0xC4F8FAFF),
    cardSurface: Color(0xCCFFFFFF),
    borderSubtle: Color(0xD9FFFFFF),
    specularHighlight: Color(0xEBFFFFFF),
    cardShadowColor: Color(0x213B82F6),
    backdropColors: [Color(0xFF60A5FA), Color(0xFFF472B6), Color(0xFF34D399)],
    cardRadius: 20,
    cardBorderWidth: 1.3,
    primary: Color(0xFF2563EB),
    onPrimary: Color(0xFFFFFFFF),
    primaryContainer: Color(0xFFDBEAFE),
    onPrimaryContainer: Color(0xFF1E3A8A),
    secondary: Color(0xFFA21CAF),
    onSecondary: Color(0xFFFFFFFF),
    secondaryContainer: Color(0xFFFAE8FF),
    onSecondaryContainer: Color(0xFF701A75),
    onSurface: Color(0xFF111834),
    onSurfaceVariant: Color(0xFF475577),
    success: Color(0xFF047857),
    successSoft: Color(0xFFD1FAE5),
    warning: Color(0xFFB45309),
    warningSoft: Color(0xFFFEF3C7),
    info: Color(0xFF0369A1),
    infoSoft: Color(0xFFE0F2FE),
    error: Color(0xFFDC2626),
  );

  static const PeerBoltPalette frutigerAero = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.frutigerAero,
    brandStart: Color(0xFF0284C7),
    brandMid: Color(0xFF06B6D4),
    brandEnd: Color(0xFF10B981),
    canvas: Color(0xFFE0F5FF),
    appBarSurface: Color(0xD4E0F5FF),
    navSurface: Color(0xE0F0FAFF),
    cardSurface: Color(0xE6FFFFFF),
    borderSubtle: Color(0xFF7DD3FC),
    specularHighlight: Color(0xD9FFFFFF),
    cardShadowColor: Color(0x2B0284C7),
    backdropColors: [Color(0xFF38BDF8), Color(0xFF2DD4BF), Color(0xFF4ADE80)],
    cardRadius: 20,
    cardBorderWidth: 1.25,
    primary: Color(0xFF0277BD),
    onPrimary: Color(0xFFFFFFFF),
    primaryContainer: Color(0xFFCBEFFF),
    onPrimaryContainer: Color(0xFF01436B),
    secondary: Color(0xFF047857),
    onSecondary: Color(0xFFFFFFFF),
    secondaryContainer: Color(0xFFCCFBF1),
    onSecondaryContainer: Color(0xFF064E3B),
    onSurface: Color(0xFF082F49),
    onSurfaceVariant: Color(0xFF1E5673),
    success: Color(0xFF047857),
    successSoft: Color(0xFFD1FAE5),
    warning: Color(0xFFB45309),
    warningSoft: Color(0xFFFEF3C7),
    info: Color(0xFF0277BD),
    infoSoft: Color(0xFFDCF3FF),
    error: Color(0xFFDC2626),
  );

  static const PeerBoltPalette holoChrome = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.iridescent,
    brandStart: Color(0xFF22D3EE),
    brandMid: Color(0xFFA855F7),
    brandEnd: Color(0xFFF472B6),
    canvas: Color(0xFF090912),
    appBarSurface: Color(0xCF090912),
    navSurface: Color(0xDE101120),
    cardSurface: Color(0xE0141626),
    borderSubtle: Color(0x70A855F7),
    specularHighlight: Color(0x38E2E8F0),
    cardShadowColor: Color(0x47A855F7),
    backdropColors: [Color(0xFF22D3EE), Color(0xFFA855F7), Color(0xFFFB7185)],
    cardRadius: 18,
    cardBorderWidth: 1.35,
    primary: Color(0xFF67E8F9),
    onPrimary: Color(0xFF041F26),
    primaryContainer: Color(0xFF1B2A38),
    onPrimaryContainer: Color(0xFFCFFAFE),
    secondary: Color(0xFFF472B6),
    onSecondary: Color(0xFF2D061A),
    secondaryContainer: Color(0xFF36192C),
    onSecondaryContainer: Color(0xFFFCE7F3),
    onSurface: Color(0xFFF5F6FA),
    onSurfaceVariant: Color(0xFFB4B9D1),
    success: Color(0xFF4ADE80),
    successSoft: Color(0xCC112A22),
    warning: Color(0xFFFBBF24),
    warningSoft: Color(0xCC2F2411),
    info: Color(0xFF67E8F9),
    infoSoft: Color(0xCC112A36),
    error: Color(0xFFFB7185),
  );

  static const PeerBoltPalette synthwaveVolt = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.neonBloom,
    brandStart: Color(0xFFF43F5E),
    brandMid: Color(0xFFD946EF),
    brandEnd: Color(0xFF06B6D4),
    canvas: Color(0xFF0D061C),
    appBarSurface: Color(0xCF0D061C),
    navSurface: Color(0xE0140A29),
    cardSurface: Color(0xE0190E33),
    borderSubtle: Color(0x7AF43F5E),
    specularHighlight: Color(0x42FF66C4),
    cardShadowColor: Color(0x52EC4899),
    backdropColors: [Color(0xFFEC4899), Color(0xFF7C3AED), Color(0xFF06B6D4)],
    cardRadius: 18,
    cardBorderWidth: 1.35,
    primary: Color(0xFFFF66C4),
    onPrimary: Color(0xFF1E0214),
    primaryContainer: Color(0xFF3E1036),
    onPrimaryContainer: Color(0xFFFFD6EE),
    secondary: Color(0xFF22D3EE),
    onSecondary: Color(0xFF031D24),
    secondaryContainer: Color(0xFF0F2D3A),
    onSecondaryContainer: Color(0xFFCFFAFE),
    onSurface: Color(0xFFFAF5FF),
    onSurfaceVariant: Color(0xFFC4B5E0),
    success: Color(0xFF34D399),
    successSoft: Color(0xCC112C24),
    warning: Color(0xFFFBBF24),
    warningSoft: Color(0xCC31210F),
    info: Color(0xFF22D3EE),
    infoSoft: Color(0xCC0D2936),
    error: Color(0xFFFB7185),
  );

  static const PeerBoltPalette bioAbyss = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.liquidGlass,
    brandStart: Color(0xFF0EA5E9),
    brandMid: Color(0xFF14B8A6),
    brandEnd: Color(0xFF34D399),
    canvas: Color(0xFF041016),
    appBarSurface: Color(0xBD041016),
    navSurface: Color(0xBD071921),
    cardSurface: Color(0xC20A2029),
    borderSubtle: Color(0x5C2DD4BF),
    specularHighlight: Color(0x3D99F6E4),
    cardShadowColor: Color(0x66020B10),
    backdropColors: [Color(0xFF14B8A6), Color(0xFF0EA5E9), Color(0xFF10B981)],
    cardRadius: 20,
    cardBorderWidth: 1.2,
    primary: Color(0xFF34D399),
    onPrimary: Color(0xFF022117),
    primaryContainer: Color(0xFF0D332B),
    onPrimaryContainer: Color(0xFFC6FCEF),
    secondary: Color(0xFF38BDF8),
    onSecondary: Color(0xFF031B2E),
    secondaryContainer: Color(0xFF0C2D40),
    onSecondaryContainer: Color(0xFFD6F2FF),
    onSurface: Color(0xFFE6FFFA),
    onSurfaceVariant: Color(0xFF9AC9C6),
    success: Color(0xFF34D399),
    successSoft: Color(0xCC0D3026),
    warning: Color(0xFFFBBF24),
    warningSoft: Color(0xCC2E2411),
    info: Color(0xFF38BDF8),
    infoSoft: Color(0xCC0B2A3C),
    error: Color(0xFFFB7185),
  );

  static const PeerBoltPalette sunsetClay = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.claymorphism,
    brandStart: Color(0xFFF97316),
    brandMid: Color(0xFFF43F5E),
    brandEnd: Color(0xFFA855F7),
    canvas: Color(0xFFFFF1E6),
    appBarSurface: Color(0xE0FFF1E6),
    navSurface: Color(0xFFFFF8F2),
    cardSurface: Color(0xFFFFFCF9),
    borderSubtle: Color(0xFFFED7BF),
    specularHighlight: Color(0xFFFFFFFF),
    cardShadowColor: Color(0x33EA580C),
    backdropColors: [Color(0xFFFDBA74), Color(0xFFFDA4AF), Color(0xFFFDE68A)],
    cardRadius: 22,
    cardBorderWidth: 1.5,
    primary: Color(0xFFC93B0B),
    onPrimary: Color(0xFFFFFFFF),
    primaryContainer: Color(0xFFFFE2D1),
    onPrimaryContainer: Color(0xFF7A1F05),
    secondary: Color(0xFF9D174D),
    onSecondary: Color(0xFFFFFFFF),
    secondaryContainer: Color(0xFFFCE7F3),
    onSecondaryContainer: Color(0xFF701A3C),
    onSurface: Color(0xFF2D1610),
    onSurfaceVariant: Color(0xFF6E463A),
    success: Color(0xFF15803D),
    successSoft: Color(0xFFE3F9EB),
    warning: Color(0xFFB45309),
    warningSoft: Color(0xFFFEF3C7),
    info: Color(0xFF0369A1),
    infoSoft: Color(0xFFE0F2FE),
    error: Color(0xFFBE123C),
  );

  static const PeerBoltPalette popBrutalist = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.neoBrutalist,
    brandStart: Color(0xFF2563EB),
    brandMid: Color(0xFFEC4899),
    brandEnd: Color(0xFFF59E0B),
    canvas: Color(0xFFFFFBEB),
    appBarSurface: Color(0xFFFFFBEB),
    navSurface: Color(0xFFFFF7D6),
    cardSurface: Color(0xFFFFFFFF),
    borderSubtle: Color(0xFF14141F),
    specularHighlight: Color(0xFFFEF08A),
    cardShadowColor: Color(0xFF14141F),
    backdropColors: [Color(0xFFFEF08A), Color(0xFFBFDBFE), Color(0xFFFBCFE8)],
    cardRadius: 10,
    cardBorderWidth: 2.0,
    primary: Color(0xFF2563EB),
    onPrimary: Color(0xFFFFFFFF),
    primaryContainer: Color(0xFFFEF08A),
    onPrimaryContainer: Color(0xFF14141F),
    secondary: Color(0xFFBE123C),
    onSecondary: Color(0xFFFFFFFF),
    secondaryContainer: Color(0xFFBBF7D0),
    onSecondaryContainer: Color(0xFF0F291A),
    onSurface: Color(0xFF14141F),
    onSurfaceVariant: Color(0xFF3F3F56),
    success: Color(0xFF15803D),
    successSoft: Color(0xFFDCFCE7),
    warning: Color(0xFFB45309),
    warningSoft: Color(0xFFFEF08A),
    info: Color(0xFF1D4ED8),
    infoSoft: Color(0xFFDBEAFE),
    error: Color(0xFFBE123C),
  );

  static const PeerBoltPalette lavenderSoft = PeerBoltPalette(
    materialStyle: PeerBoltMaterialStyle.neumorphism,
    brandStart: Color(0xFF6366F1),
    brandMid: Color(0xFF8B5CF6),
    brandEnd: Color(0xFF06B6D4),
    canvas: Color(0xFFE8ECFA),
    appBarSurface: Color(0xE8E8ECFA),
    navSurface: Color(0xFFECEFFA),
    cardSurface: Color(0xFFEDF0FC),
    borderSubtle: Color(0xFFD5DCF5),
    specularHighlight: Color(0xF5FFFFFF),
    cardShadowColor: Color(0xFFBEC6E3),
    backdropColors: [Color(0xFFE0E7FF), Color(0xFFEDE9FE), Color(0xFFDCEAFE)],
    cardRadius: 20,
    cardBorderWidth: 1.0,
    primary: Color(0xFF5B3FD6),
    onPrimary: Color(0xFFFFFFFF),
    primaryContainer: Color(0xFFDDD6FE),
    onPrimaryContainer: Color(0xFF2E1065),
    secondary: Color(0xFF0F766E),
    onSecondary: Color(0xFFFFFFFF),
    secondaryContainer: Color(0xFFCCFBF1),
    onSecondaryContainer: Color(0xFF115E59),
    onSurface: Color(0xFF1A1D3A),
    onSurfaceVariant: Color(0xFF4C5278),
    success: Color(0xFF0F766E),
    successSoft: Color(0xFFD6F7F2),
    warning: Color(0xFFB45309),
    warningSoft: Color(0xFFFEF3C7),
    info: Color(0xFF4338CA),
    infoSoft: Color(0xFFE0E7FF),
    error: Color(0xFFDC2626),
  );

  static PeerBoltPalette forPreset(
    PeerBoltThemePreset preset, {
    Brightness platformBrightness = Brightness.light,
  }) {
    return switch (preset) {
      PeerBoltThemePreset.system =>
        platformBrightness == Brightness.dark ? dark : light,
      PeerBoltThemePreset.light => light,
      PeerBoltThemePreset.dark => dark,
      PeerBoltThemePreset.liquidPrism => liquidPrism,
      PeerBoltThemePreset.auroraFrost => auroraFrost,
      PeerBoltThemePreset.frutigerAero => frutigerAero,
      PeerBoltThemePreset.holoChrome => holoChrome,
      PeerBoltThemePreset.synthwaveVolt => synthwaveVolt,
      PeerBoltThemePreset.bioAbyss => bioAbyss,
      PeerBoltThemePreset.sunsetClay => sunsetClay,
      PeerBoltThemePreset.popBrutalist => popBrutalist,
      PeerBoltThemePreset.lavenderSoft => lavenderSoft,
    };
  }

  @override
  PeerBoltPalette copyWith({
    PeerBoltMaterialStyle? materialStyle,
    Color? brandStart,
    Color? brandMid,
    Color? brandEnd,
    Color? canvas,
    Color? appBarSurface,
    Color? navSurface,
    Color? cardSurface,
    Color? borderSubtle,
    Color? specularHighlight,
    Color? cardShadowColor,
    List<Color>? backdropColors,
    double? cardRadius,
    double? cardBorderWidth,
    Color? primary,
    Color? onPrimary,
    Color? primaryContainer,
    Color? onPrimaryContainer,
    Color? secondary,
    Color? onSecondary,
    Color? secondaryContainer,
    Color? onSecondaryContainer,
    Color? onSurface,
    Color? onSurfaceVariant,
    Color? success,
    Color? successSoft,
    Color? warning,
    Color? warningSoft,
    Color? info,
    Color? infoSoft,
    Color? error,
  }) {
    return PeerBoltPalette(
      materialStyle: materialStyle ?? this.materialStyle,
      brandStart: brandStart ?? this.brandStart,
      brandMid: brandMid ?? this.brandMid,
      brandEnd: brandEnd ?? this.brandEnd,
      canvas: canvas ?? this.canvas,
      appBarSurface: appBarSurface ?? this.appBarSurface,
      navSurface: navSurface ?? this.navSurface,
      cardSurface: cardSurface ?? this.cardSurface,
      borderSubtle: borderSubtle ?? this.borderSubtle,
      specularHighlight: specularHighlight ?? this.specularHighlight,
      cardShadowColor: cardShadowColor ?? this.cardShadowColor,
      backdropColors: backdropColors ?? this.backdropColors,
      cardRadius: cardRadius ?? this.cardRadius,
      cardBorderWidth: cardBorderWidth ?? this.cardBorderWidth,
      primary: primary ?? this.primary,
      onPrimary: onPrimary ?? this.onPrimary,
      primaryContainer: primaryContainer ?? this.primaryContainer,
      onPrimaryContainer: onPrimaryContainer ?? this.onPrimaryContainer,
      secondary: secondary ?? this.secondary,
      onSecondary: onSecondary ?? this.onSecondary,
      secondaryContainer: secondaryContainer ?? this.secondaryContainer,
      onSecondaryContainer: onSecondaryContainer ?? this.onSecondaryContainer,
      onSurface: onSurface ?? this.onSurface,
      onSurfaceVariant: onSurfaceVariant ?? this.onSurfaceVariant,
      success: success ?? this.success,
      successSoft: successSoft ?? this.successSoft,
      warning: warning ?? this.warning,
      warningSoft: warningSoft ?? this.warningSoft,
      info: info ?? this.info,
      infoSoft: infoSoft ?? this.infoSoft,
      error: error ?? this.error,
    );
  }

  @override
  PeerBoltPalette lerp(ThemeExtension<PeerBoltPalette>? other, double t) {
    if (other is! PeerBoltPalette) return this;
    final count = backdropColors.length < other.backdropColors.length
        ? backdropColors.length
        : other.backdropColors.length;
    return PeerBoltPalette(
      materialStyle: t < 0.5 ? materialStyle : other.materialStyle,
      brandStart: Color.lerp(brandStart, other.brandStart, t)!,
      brandMid: Color.lerp(brandMid, other.brandMid, t)!,
      brandEnd: Color.lerp(brandEnd, other.brandEnd, t)!,
      canvas: Color.lerp(canvas, other.canvas, t)!,
      appBarSurface: Color.lerp(appBarSurface, other.appBarSurface, t)!,
      navSurface: Color.lerp(navSurface, other.navSurface, t)!,
      cardSurface: Color.lerp(cardSurface, other.cardSurface, t)!,
      borderSubtle: Color.lerp(borderSubtle, other.borderSubtle, t)!,
      specularHighlight: Color.lerp(specularHighlight, other.specularHighlight, t)!,
      cardShadowColor: Color.lerp(cardShadowColor, other.cardShadowColor, t)!,
      backdropColors: List<Color>.generate(
        count,
        (i) => Color.lerp(backdropColors[i], other.backdropColors[i], t)!,
      ),
      cardRadius: lerpDouble(cardRadius, other.cardRadius, t)!,
      cardBorderWidth: lerpDouble(cardBorderWidth, other.cardBorderWidth, t)!,
      primary: Color.lerp(primary, other.primary, t)!,
      onPrimary: Color.lerp(onPrimary, other.onPrimary, t)!,
      primaryContainer: Color.lerp(primaryContainer, other.primaryContainer, t)!,
      onPrimaryContainer: Color.lerp(onPrimaryContainer, other.onPrimaryContainer, t)!,
      secondary: Color.lerp(secondary, other.secondary, t)!,
      onSecondary: Color.lerp(onSecondary, other.onSecondary, t)!,
      secondaryContainer: Color.lerp(secondaryContainer, other.secondaryContainer, t)!,
      onSecondaryContainer: Color.lerp(onSecondaryContainer, other.onSecondaryContainer, t)!,
      onSurface: Color.lerp(onSurface, other.onSurface, t)!,
      onSurfaceVariant: Color.lerp(onSurfaceVariant, other.onSurfaceVariant, t)!,
      success: Color.lerp(success, other.success, t)!,
      successSoft: Color.lerp(successSoft, other.successSoft, t)!,
      warning: Color.lerp(warning, other.warning, t)!,
      warningSoft: Color.lerp(warningSoft, other.warningSoft, t)!,
      info: Color.lerp(info, other.info, t)!,
      infoSoft: Color.lerp(infoSoft, other.infoSoft, t)!,
      error: Color.lerp(error, other.error, t)!,
    );
  }
}

extension PeerBoltThemeContext on BuildContext {
  PeerBoltPalette get pbColors {
    final theme = Theme.of(this);
    return theme.extension<PeerBoltPalette>() ??
        (theme.brightness == Brightness.dark
            ? PeerBoltPalette.dark
            : PeerBoltPalette.light);
  }
}

/// Backward-compatible classic Light/Dark theme builder.
ThemeData buildPeerBoltTheme(Brightness brightness) {
  return buildPeerBoltThemeForPreset(
    brightness == Brightness.dark
        ? PeerBoltThemePreset.dark
        : PeerBoltThemePreset.light,
  );
}

/// Builds a full Material 3 [ThemeData] for any [PeerBoltThemePreset].
ThemeData buildPeerBoltThemeForPreset(
  PeerBoltThemePreset preset, {
  Brightness platformBrightness = Brightness.light,
}) {
  final brightness = preset.fixedBrightness ?? platformBrightness;
  final isDark = brightness == Brightness.dark;
  final palette = PeerBoltPalette.forPreset(
    preset,
    platformBrightness: platformBrightness,
  );
  final base = ColorScheme.fromSeed(
    seedColor: palette.primary,
    brightness: brightness,
  );

  final solidCard = Color.alphaBlend(palette.cardSurface, palette.canvas);
  final surfaceLow = Color.lerp(palette.canvas, solidCard, 0.55)!;
  final surfaceContainer = Color.lerp(palette.canvas, palette.primary, isDark ? 0.12 : 0.06)!;
  final surfaceHigh = Color.lerp(palette.canvas, palette.primary, isDark ? 0.18 : 0.11)!;
  final surfaceHighest = Color.lerp(palette.canvas, palette.primary, isDark ? 0.25 : 0.16)!;

  final scheme = base.copyWith(
    primary: palette.primary,
    onPrimary: palette.onPrimary,
    primaryContainer: palette.primaryContainer,
    onPrimaryContainer: palette.onPrimaryContainer,
    secondary: palette.secondary,
    onSecondary: palette.onSecondary,
    secondaryContainer: palette.secondaryContainer,
    onSecondaryContainer: palette.onSecondaryContainer,
    error: palette.error,
    surface: palette.canvas,
    onSurface: palette.onSurface,
    onSurfaceVariant: palette.onSurfaceVariant,
    surfaceContainerLowest: solidCard,
    surfaceContainerLow: surfaceLow,
    surfaceContainer: surfaceContainer,
    surfaceContainerHigh: surfaceHigh,
    surfaceContainerHighest: surfaceHighest,
    outlineVariant: palette.borderSubtle,
  );

  final isBrutalist = palette.materialStyle == PeerBoltMaterialStyle.neoBrutalist;
  final isClay = palette.materialStyle == PeerBoltMaterialStyle.claymorphism;
  final isNeon = palette.materialStyle == PeerBoltMaterialStyle.neonBloom;
  final btnRadius = isBrutalist ? 8.0 : (isClay ? 16.0 : 12.0);
  final buttonShape = RoundedRectangleBorder(
    borderRadius: BorderRadius.circular(btnRadius),
    side: isBrutalist
        ? BorderSide(color: palette.borderSubtle, width: 1.8)
        : BorderSide.none,
  );
  final cardElevation = switch (palette.materialStyle) {
    PeerBoltMaterialStyle.claymorphism => 5.0,
    PeerBoltMaterialStyle.neonBloom => 4.0,
    PeerBoltMaterialStyle.frutigerAero => 2.5,
    _ => 0.0,
  };

  return ThemeData(
    useMaterial3: true,
    brightness: brightness,
    colorScheme: scheme,
    canvasColor: solidCard,
    scaffoldBackgroundColor: palette.canvas,
    hoverColor: scheme.primary.withValues(alpha: isDark ? 0.10 : 0.06),
    focusColor: scheme.primary.withValues(alpha: isDark ? 0.16 : 0.11),
    highlightColor: scheme.primary.withValues(alpha: isDark ? 0.12 : 0.08),
    splashColor: scheme.primary.withValues(alpha: isDark ? 0.16 : 0.10),
    extensions: <ThemeExtension<dynamic>>[palette],
    appBarTheme: AppBarTheme(
      centerTitle: false,
      elevation: 0,
      scrolledUnderElevation: 0,
      backgroundColor: palette.appBarSurface,
      surfaceTintColor: Colors.transparent,
      foregroundColor: scheme.onSurface,
      titleTextStyle: TextStyle(
        fontSize: 19,
        fontWeight: isBrutalist ? FontWeight.w800 : FontWeight.w700,
        letterSpacing: -0.25,
        color: scheme.onSurface,
      ),
    ),
    cardTheme: CardThemeData(
      elevation: cardElevation,
      shadowColor: palette.cardShadowColor,
      color: palette.cardSurface,
      surfaceTintColor: Colors.transparent,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(palette.cardRadius),
        side: BorderSide(
          color: palette.borderSubtle,
          width: palette.cardBorderWidth,
        ),
      ),
    ),
    dialogTheme: DialogThemeData(
      elevation: isNeon ? 8 : 0,
      shadowColor: palette.cardShadowColor,
      backgroundColor: solidCard,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(isBrutalist ? 12 : 20),
        side: BorderSide(
          color: palette.borderSubtle,
          width: palette.cardBorderWidth,
        ),
      ),
    ),
    bottomSheetTheme: BottomSheetThemeData(
      elevation: 0,
      backgroundColor: solidCard,
      surfaceTintColor: Colors.transparent,
      showDragHandle: true,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(
          top: Radius.circular(isBrutalist ? 14 : 22),
        ),
      ),
    ),
    tabBarTheme: TabBarThemeData(
      labelColor: scheme.primary,
      unselectedLabelColor: scheme.onSurfaceVariant,
      indicatorColor: scheme.primary,
      dividerColor: palette.borderSubtle,
      labelStyle: const TextStyle(fontWeight: FontWeight.w700, fontSize: 13.5),
      unselectedLabelStyle: const TextStyle(fontWeight: FontWeight.w500, fontSize: 13.5),
    ),
    navigationRailTheme: NavigationRailThemeData(
      backgroundColor: palette.navSurface,
      indicatorColor: isBrutalist
          ? scheme.primaryContainer
          : scheme.primary.withValues(alpha: isDark ? 0.22 : 0.14),
      indicatorShape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(btnRadius),
        side: isBrutalist
            ? BorderSide(color: palette.borderSubtle, width: 1.8)
            : BorderSide.none,
      ),
      selectedIconTheme: IconThemeData(
        color: isBrutalist ? scheme.onPrimaryContainer : scheme.primary,
        size: 22,
      ),
      unselectedIconTheme: IconThemeData(color: scheme.onSurfaceVariant, size: 22),
      selectedLabelTextStyle: TextStyle(
        color: isBrutalist ? scheme.onSurface : scheme.primary,
        fontWeight: FontWeight.w700,
        fontSize: 13,
      ),
      unselectedLabelTextStyle: TextStyle(
        color: scheme.onSurfaceVariant,
        fontWeight: FontWeight.w500,
        fontSize: 13,
      ),
    ),
    navigationBarTheme: NavigationBarThemeData(
      height: 66,
      elevation: 0,
      backgroundColor: palette.navSurface,
      surfaceTintColor: Colors.transparent,
      indicatorColor: isBrutalist
          ? scheme.primaryContainer
          : scheme.primary.withValues(alpha: isDark ? 0.24 : 0.15),
      indicatorShape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(btnRadius),
        side: isBrutalist
            ? BorderSide(color: palette.borderSubtle, width: 1.8)
            : BorderSide.none,
      ),
      iconTheme: WidgetStateProperty.resolveWith((states) {
        final selected = states.contains(WidgetState.selected);
        return IconThemeData(
          color: selected
              ? (isBrutalist ? scheme.onPrimaryContainer : scheme.primary)
              : scheme.onSurfaceVariant,
          size: 22,
        );
      }),
      labelTextStyle: WidgetStateProperty.resolveWith((states) {
        final selected = states.contains(WidgetState.selected);
        return TextStyle(
          color: selected
              ? (isBrutalist ? scheme.onSurface : scheme.primary)
              : scheme.onSurfaceVariant,
          fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
          fontSize: 12,
        );
      }),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStatePropertyAll(
          RoundedRectangleBorder(borderRadius: BorderRadius.circular(btnRadius)),
        ),
        side: WidgetStatePropertyAll(
          BorderSide(color: palette.borderSubtle, width: palette.cardBorderWidth),
        ),
        backgroundColor: WidgetStateProperty.resolveWith((states) {
          if (states.contains(WidgetState.selected)) {
            return scheme.primaryContainer;
          }
          return palette.cardSurface;
        }),
        foregroundColor: WidgetStateProperty.resolveWith((states) {
          if (states.contains(WidgetState.selected)) {
            return scheme.onPrimaryContainer;
          }
          return scheme.onSurfaceVariant;
        }),
        textStyle: WidgetStateProperty.resolveWith((states) {
          return TextStyle(
            fontWeight: states.contains(WidgetState.selected)
                ? FontWeight.w700
                : FontWeight.w500,
            fontSize: 13,
          );
        }),
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        shape: buttonShape,
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 11),
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    elevatedButtonTheme: ElevatedButtonThemeData(
      style: ElevatedButton.styleFrom(
        elevation: isBrutalist ? 0 : (isClay ? 3 : 0),
        shadowColor: palette.cardShadowColor,
        backgroundColor: scheme.primary,
        foregroundColor: scheme.onPrimary,
        shape: buttonShape,
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 11),
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(btnRadius)),
        side: BorderSide(color: palette.borderSubtle, width: palette.cardBorderWidth),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(btnRadius)),
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: solidCard,
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(btnRadius),
        borderSide: BorderSide(color: palette.borderSubtle, width: palette.cardBorderWidth),
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(btnRadius),
        borderSide: BorderSide(color: palette.borderSubtle, width: palette.cardBorderWidth),
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(btnRadius),
        borderSide: BorderSide(color: scheme.primary, width: isBrutalist ? 2.2 : 1.7),
      ),
      contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
    ),
    snackBarTheme: SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(btnRadius),
      ),
    ),
    popupMenuTheme: PopupMenuThemeData(
      elevation: 4,
      color: solidCard,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(isBrutalist ? 10 : 14),
        side: BorderSide(color: palette.borderSubtle, width: palette.cardBorderWidth),
      ),
    ),
    dividerTheme: DividerThemeData(
      color: palette.borderSubtle.withValues(alpha: isBrutalist ? 0.35 : 0.75),
      thickness: 1,
      space: 1,
    ),
    chipTheme: ChipThemeData(
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(btnRadius)),
      side: BorderSide(color: palette.borderSubtle, width: isBrutalist ? 1.5 : 1.0),
    ),
    listTileTheme: ListTileThemeData(
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(btnRadius)),
    ),
  );
}

/// Computes horizontal content padding that keeps wide desktop screens readable
/// without moving scrollbars inward or constraining mobile layouts.
double pbResponsiveHorizontalPadding(
  BuildContext context, {
  double maxContentWidth = 960,
  double minPadding = 16,
  double? availableWidth,
}) {
  final width = availableWidth ?? () {
    final screenW = MediaQuery.sizeOf(context).width;
    final railW = screenW >= 1120 ? 216.0 : (screenW >= 840 ? 76.0 : 0.0);
    return screenW - railW;
  }();
  final side = (width - maxContentWidth) / 2.0;
  return side > minPadding ? side : minPadding;
}

/// Cached GPU-friendly ambient backdrop painted once behind [MainNavigationShell].
class PeerBoltAmbientBackdrop extends StatelessWidget {
  final PeerBoltPalette? paletteOverride;

  const PeerBoltAmbientBackdrop({super.key, this.paletteOverride});

  @override
  Widget build(BuildContext context) {
    final palette = paletteOverride ?? context.pbColors;
    return RepaintBoundary(
      child: CustomPaint(
        painter: _AmbientBackdropPainter(palette: palette),
        size: Size.infinite,
      ),
    );
  }
}

class _AmbientBackdropPainter extends CustomPainter {
  final PeerBoltPalette palette;

  const _AmbientBackdropPainter({required this.palette});

  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    canvas.drawRect(rect, Paint()..color = palette.canvas);

    if (!palette.hasAmbientBackdrop || palette.backdropColors.length < 3) {
      return;
    }

    final c0 = palette.backdropColors[0];
    final c1 = palette.backdropColors[1];
    final c2 = palette.backdropColors[2];
    final maxDim = size.longestSide;

    void drawOrb(Offset center, double radius, Color color, double opacity) {
      final paint = Paint()
        ..shader = RadialGradient(
          colors: [
            color.withValues(alpha: opacity),
            color.withValues(alpha: opacity * 0.35),
            color.withValues(alpha: 0.0),
          ],
          stops: const [0.0, 0.55, 1.0],
        ).createShader(Rect.fromCircle(center: center, radius: radius));
      canvas.drawCircle(center, radius, paint);
    }

    switch (palette.materialStyle) {
      case PeerBoltMaterialStyle.liquidGlass:
        drawOrb(Offset(size.width * 0.14, size.height * 0.16), maxDim * 0.46, c0, 0.40);
        drawOrb(Offset(size.width * 0.86, size.height * 0.22), maxDim * 0.44, c1, 0.34);
        drawOrb(Offset(size.width * 0.54, size.height * 0.86), maxDim * 0.48, c2, 0.36);
        break;
      case PeerBoltMaterialStyle.glassmorphism:
        drawOrb(Offset(size.width * 0.12, size.height * 0.14), maxDim * 0.48, c0, 0.34);
        drawOrb(Offset(size.width * 0.88, size.height * 0.24), maxDim * 0.46, c1, 0.30);
        drawOrb(Offset(size.width * 0.45, size.height * 0.88), maxDim * 0.48, c2, 0.28);
        break;
      case PeerBoltMaterialStyle.frutigerAero:
        final skyWash = Paint()
          ..shader = LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: [
              c0.withValues(alpha: 0.34),
              palette.canvas,
              c2.withValues(alpha: 0.22),
            ],
          ).createShader(rect);
        canvas.drawRect(rect, skyWash);
        drawOrb(Offset(size.width * 0.18, size.height * 0.12), maxDim * 0.36, Colors.white, 0.55);
        drawOrb(Offset(size.width * 0.82, size.height * 0.78), maxDim * 0.38, c1, 0.28);
        break;
      case PeerBoltMaterialStyle.iridescent:
        drawOrb(Offset(size.width * 0.16, size.height * 0.20), maxDim * 0.40, c0, 0.24);
        drawOrb(Offset(size.width * 0.82, size.height * 0.18), maxDim * 0.42, c1, 0.28);
        drawOrb(Offset(size.width * 0.72, size.height * 0.84), maxDim * 0.44, c2, 0.24);
        break;
      case PeerBoltMaterialStyle.neonBloom:
        drawOrb(Offset(size.width * 0.20, size.height * 0.14), maxDim * 0.44, c0, 0.30);
        drawOrb(Offset(size.width * 0.84, size.height * 0.82), maxDim * 0.46, c2, 0.28);
        drawOrb(Offset(size.width * 0.55, size.height * 0.42), maxDim * 0.40, c1, 0.20);
        break;
      case PeerBoltMaterialStyle.claymorphism:
        drawOrb(Offset(size.width * 0.15, size.height * 0.16), maxDim * 0.44, c0, 0.28);
        drawOrb(Offset(size.width * 0.86, size.height * 0.82), maxDim * 0.44, c1, 0.24);
        drawOrb(Offset(size.width * 0.72, size.height * 0.18), maxDim * 0.34, c2, 0.26);
        break;
      case PeerBoltMaterialStyle.neoBrutalist:
        // Subtle poster color corner accents + crisp dot matrix (zero muddiness).
        drawOrb(Offset(size.width * 0.92, size.height * 0.10), maxDim * 0.28, c0, 0.35);
        drawOrb(Offset(size.width * 0.08, size.height * 0.90), maxDim * 0.26, c1, 0.28);
        final dotPaint = Paint()..color = palette.borderSubtle.withValues(alpha: 0.07);
        const step = 28.0;
        for (double y = 14; y < size.height; y += step) {
          for (double x = 14; x < size.width; x += step) {
            canvas.drawCircle(Offset(x, y), 1.1, dotPaint);
          }
        }
        break;
      case PeerBoltMaterialStyle.neumorphism:
        final subtleWash = Paint()
          ..shader = LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: [
              Colors.white.withValues(alpha: 0.28),
              palette.canvas,
              c0.withValues(alpha: 0.22),
            ],
          ).createShader(rect);
        canvas.drawRect(rect, subtleWash);
        break;
      case PeerBoltMaterialStyle.clean:
        break;
    }
  }

  @override
  bool shouldRepaint(covariant _AmbientBackdropPainter oldDelegate) =>
      oldDelegate.palette != palette;
}

/// Material-aware container for focal cards (Peer cards, TransferProgressCard, etc.).
///
/// Set [enableBlur] to `true` ONLY on static non-scrolling chrome (like
/// [TransferProgressCard]) to preserve 120–165 Hz scrolling smoothness.
class PeerBoltSurface extends StatelessWidget {
  final Widget child;
  final EdgeInsetsGeometry? margin;
  final EdgeInsetsGeometry? padding;
  final Color? accentBorderColor;
  final double? borderRadiusOverride;
  final bool enableBlur;
  final VoidCallback? onTap;

  const PeerBoltSurface({
    super.key,
    required this.child,
    this.margin,
    this.padding,
    this.accentBorderColor,
    this.borderRadiusOverride,
    this.enableBlur = false,
    this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    final pb = context.pbColors;
    final radius = borderRadiusOverride ?? pb.cardRadius;
    final br = BorderRadius.circular(radius);
    final style = pb.materialStyle;
    final isDark = Theme.of(context).brightness == Brightness.dark;

    final List<BoxShadow> shadows = switch (style) {
      PeerBoltMaterialStyle.neoBrutalist => [
          BoxShadow(
            color: pb.cardShadowColor,
            offset: const Offset(4, 4),
            blurRadius: 0,
            spreadRadius: 0,
          ),
        ],
      PeerBoltMaterialStyle.neumorphism => [
          BoxShadow(
            color: pb.specularHighlight,
            offset: const Offset(-4, -4),
            blurRadius: 10,
          ),
          BoxShadow(
            color: pb.cardShadowColor.withValues(alpha: 0.72),
            offset: const Offset(5, 5),
            blurRadius: 12,
          ),
        ],
      PeerBoltMaterialStyle.claymorphism => [
          BoxShadow(
            color: pb.cardShadowColor,
            offset: const Offset(0, 8),
            blurRadius: 18,
            spreadRadius: -4,
          ),
        ],
      PeerBoltMaterialStyle.neonBloom => [
          BoxShadow(
            color: (accentBorderColor ?? pb.primary).withValues(alpha: 0.24),
            offset: const Offset(0, 4),
            blurRadius: 16,
            spreadRadius: -2,
          ),
        ],
      PeerBoltMaterialStyle.liquidGlass ||
      PeerBoltMaterialStyle.glassmorphism ||
      PeerBoltMaterialStyle.frutigerAero ||
      PeerBoltMaterialStyle.iridescent => [
          BoxShadow(
            color: pb.cardShadowColor,
            offset: const Offset(0, 6),
            blurRadius: 16,
            spreadRadius: -4,
          ),
        ],
      PeerBoltMaterialStyle.clean => enableBlur
          ? [
              BoxShadow(
                color: Colors.black.withValues(alpha: isDark ? 0.30 : 0.08),
                offset: const Offset(0, 6),
                blurRadius: 18,
              ),
            ]
          : const <BoxShadow>[],
    };

    final Gradient? sheenGradient = switch (style) {
      PeerBoltMaterialStyle.liquidGlass => LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            pb.specularHighlight.withValues(alpha: 0.16),
            Colors.transparent,
            pb.primary.withValues(alpha: 0.06),
          ],
          stops: const [0.0, 0.45, 1.0],
        ),
      PeerBoltMaterialStyle.glassmorphism => LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            Colors.white.withValues(alpha: 0.38),
            Colors.white.withValues(alpha: 0.04),
          ],
        ),
      PeerBoltMaterialStyle.frutigerAero => LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: [
            Colors.white.withValues(alpha: 0.55),
            Colors.white.withValues(alpha: 0.05),
            pb.backdropColors[0].withValues(alpha: 0.08),
          ],
          stops: const [0.0, 0.48, 1.0],
        ),
      PeerBoltMaterialStyle.iridescent => LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            pb.brandStart.withValues(alpha: 0.09),
            Colors.transparent,
            pb.brandEnd.withValues(alpha: 0.09),
          ],
        ),
      PeerBoltMaterialStyle.claymorphism => LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            Colors.white.withValues(alpha: 0.72),
            Colors.transparent,
          ],
        ),
      _ => null,
    };

    Widget inner = child;
    if (padding != null) {
      inner = Padding(padding: padding!, child: inner);
    }
    if (sheenGradient != null) {
      inner = DecoratedBox(
        decoration: BoxDecoration(gradient: sheenGradient),
        child: inner,
      );
    }
    if (onTap != null) {
      inner = Material(
        type: MaterialType.transparency,
        child: InkWell(
          borderRadius: br,
          onTap: onTap,
          child: inner,
        ),
      );
    }

    if (enableBlur && pb.usesGlassBlur) {
      inner = BackdropFilter(
        filter: ImageFilter.blur(sigmaX: 14, sigmaY: 14),
        child: inner,
      );
    }

    final borderColor = accentBorderColor ?? pb.borderSubtle;
    final isHolo = style == PeerBoltMaterialStyle.iridescent && accentBorderColor == null;

    if (isHolo) {
      return Container(
        margin: margin,
        decoration: BoxDecoration(
          borderRadius: br,
          gradient: pb.brandGradient,
          boxShadow: shadows,
        ),
        padding: EdgeInsets.all(pb.cardBorderWidth),
        child: ClipRRect(
          borderRadius: BorderRadius.circular((radius - pb.cardBorderWidth).clamp(0, radius)),
          child: ColoredBox(
            color: pb.cardSurface,
            child: inner,
          ),
        ),
      );
    }

    return Container(
      margin: margin,
      decoration: BoxDecoration(
        color: pb.cardSurface,
        borderRadius: br,
        border: Border.all(
          color: borderColor,
          width: accentBorderColor != null
              ? (pb.cardBorderWidth < 1.4 ? 1.5 : pb.cardBorderWidth)
              : pb.cardBorderWidth,
        ),
        boxShadow: shadows,
      ),
      child: ClipRRect(
        borderRadius: BorderRadius.circular((radius - pb.cardBorderWidth).clamp(0, radius)),
        child: inner,
      ),
    );
  }
}

/// Desktop-safe themed [DropdownButton] wrapper that clears stuck primary focus
/// after a pointer-opened menu closes (selection or cancel) while preserving
/// keyboard `Tab` / `Enter` focus accessibility.
class PeerBoltDropdownButton<T> extends StatefulWidget {
  final T? value;
  final List<DropdownMenuItem<T>> items;
  final ValueChanged<T?>? onChanged;
  final Widget? underline;
  final bool isExpanded;
  final double? itemHeight;
  final EdgeInsetsGeometry? padding;

  const PeerBoltDropdownButton({
    super.key,
    required this.value,
    required this.items,
    required this.onChanged,
    this.underline,
    this.isExpanded = false,
    this.itemHeight = kMinInteractiveDimension,
    this.padding,
  });

  @override
  State<PeerBoltDropdownButton<T>> createState() =>
      _PeerBoltDropdownButtonState<T>();
}

class _PeerBoltDropdownButtonState<T> extends State<PeerBoltDropdownButton<T>> {
  late final FocusNode _focusNode;
  DateTime? _lastPointerDownAt;
  bool _unfocusOnMenuClose = false;

  @override
  void initState() {
    super.initState();
    _focusNode = FocusNode(debugLabel: 'PeerBoltDropdownButton');
    _focusNode.addListener(_onFocusChange);
  }

  @override
  void dispose() {
    _focusNode.removeListener(_onFocusChange);
    _focusNode.dispose();
    super.dispose();
  }

  void _onFocusChange() {
    if (!_focusNode.hasPrimaryFocus || !_unfocusOnMenuClose) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_unfocusOnMenuClose || !_focusNode.hasPrimaryFocus) {
        return;
      }
      final route = ModalRoute.of(context);
      if (route == null || route.isCurrent) {
        _unfocusOnMenuClose = false;
        _focusNode.unfocus();
      }
    });
  }

  void _handleTap() {
    final downAt = _lastPointerDownAt;
    if (downAt != null &&
        DateTime.now().difference(downAt) < const Duration(milliseconds: 800)) {
      _unfocusOnMenuClose = true;
    } else {
      _unfocusOnMenuClose = false;
    }
    _lastPointerDownAt = null;
  }

  @override
  Widget build(BuildContext context) {
    final pb = context.pbColors;
    final cs = Theme.of(context).colorScheme;
    final solidCard = Color.alphaBlend(pb.cardSurface, pb.canvas);
    final radius = pb.materialStyle == PeerBoltMaterialStyle.neoBrutalist
        ? 8.0
        : (pb.materialStyle == PeerBoltMaterialStyle.claymorphism ? 16.0 : 12.0);

    return Listener(
      behavior: HitTestBehavior.translucent,
      onPointerDown: (_) {
        if (widget.onChanged != null) {
          _lastPointerDownAt = DateTime.now();
        }
      },
      child: DropdownButton<T>(
        focusNode: _focusNode,
        value: widget.value,
        items: widget.items,
        onChanged: widget.onChanged,
        onTap: _handleTap,
        underline: widget.underline,
        isExpanded: widget.isExpanded,
        itemHeight: widget.itemHeight,
        padding: widget.padding ??
            const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
        borderRadius: BorderRadius.circular(radius),
        dropdownColor: solidCard,
        focusColor: cs.primary.withValues(alpha: 0.14),
        icon: Icon(
          Icons.keyboard_arrow_down_rounded,
          color: cs.onSurfaceVariant,
        ),
      ),
    );
  }
}

/// Resolution-independent PeerBolt emblem matching `assets/brand/peerbolt_icon.svg`.
class PeerBoltBrandMark extends StatelessWidget {
  final double size;
  final PeerBoltPalette? paletteOverride;

  const PeerBoltBrandMark({
    super.key,
    this.size = 32,
    this.paletteOverride,
  });

  @override
  Widget build(BuildContext context) {
    final palette = paletteOverride ?? context.pbColors;
    return SizedBox(
      width: size,
      height: size,
      child: CustomPaint(
        painter: _PeerBoltBrandMarkPainter(palette: palette),
      ),
    );
  }
}

class _PeerBoltBrandMarkPainter extends CustomPainter {
  final PeerBoltPalette palette;

  const _PeerBoltBrandMarkPainter({required this.palette});

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.shortestSide / 108.0;
    final bgRect = Rect.fromLTWH(4 * s, 4 * s, 100 * s, 100 * s);
    final rrect = RRect.fromRectAndRadius(bgRect, Radius.circular(24 * s));

    final bgPaint = Paint()
      ..shader = palette.brandGradient.createShader(bgRect);
    canvas.drawRRect(rrect, bgPaint);

    final dotPaint = Paint()..color = Colors.white.withValues(alpha: 0.78);
    canvas.drawCircle(Offset(35 * s, 36 * s), 5.5 * s, dotPaint);
    canvas.drawCircle(Offset(73 * s, 72 * s), 5.5 * s, dotPaint);

    final bolt = Path()
      ..moveTo(60 * s, 24 * s)
      ..lineTo(35 * s, 57 * s)
      ..lineTo(52 * s, 57 * s)
      ..lineTo(48 * s, 84 * s)
      ..lineTo(73 * s, 51 * s)
      ..lineTo(56 * s, 51 * s)
      ..close();
    canvas.drawPath(bolt, Paint()..color = Colors.white);
  }

  @override
  bool shouldRepaint(covariant _PeerBoltBrandMarkPainter oldDelegate) =>
      oldDelegate.palette != palette;
}

/// Localized display name for a [PeerBoltThemePreset].
String localizedThemePresetName(BuildContext context, PeerBoltThemePreset preset) {
  final l10n = context.l10n;
  return switch (preset) {
    PeerBoltThemePreset.system => l10n.themePresetSystem,
    PeerBoltThemePreset.light => l10n.themePresetLight,
    PeerBoltThemePreset.dark => l10n.themePresetDark,
    PeerBoltThemePreset.liquidPrism => l10n.themePresetLiquidPrism,
    PeerBoltThemePreset.auroraFrost => l10n.themePresetAuroraFrost,
    PeerBoltThemePreset.frutigerAero => l10n.themePresetFrutigerAero,
    PeerBoltThemePreset.holoChrome => l10n.themePresetHoloChrome,
    PeerBoltThemePreset.synthwaveVolt => l10n.themePresetSynthwaveVolt,
    PeerBoltThemePreset.bioAbyss => l10n.themePresetBioAbyss,
    PeerBoltThemePreset.sunsetClay => l10n.themePresetSunsetClay,
    PeerBoltThemePreset.popBrutalist => l10n.themePresetPopBrutalist,
    PeerBoltThemePreset.lavenderSoft => l10n.themePresetLavenderSoft,
  };
}

/// Localized material style badge for a [PeerBoltThemePreset].
String localizedThemeStyleTag(BuildContext context, PeerBoltThemePreset preset) {
  final l10n = context.l10n;
  return switch (preset) {
    PeerBoltThemePreset.system => l10n.themeStyleAdaptive,
    PeerBoltThemePreset.light || PeerBoltThemePreset.dark => l10n.themeStyleClean,
    PeerBoltThemePreset.liquidPrism => l10n.themeStyleLiquidGlass,
    PeerBoltThemePreset.auroraFrost => l10n.themeStyleGlassmorphism,
    PeerBoltThemePreset.frutigerAero => l10n.themeStyleGlossyAqua,
    PeerBoltThemePreset.holoChrome => l10n.themeStyleIridescent,
    PeerBoltThemePreset.synthwaveVolt => l10n.themeStyleNeonBloom,
    PeerBoltThemePreset.bioAbyss => l10n.themeStyleBioGlass,
    PeerBoltThemePreset.sunsetClay => l10n.themeStyleClaymorphism,
    PeerBoltThemePreset.popBrutalist => l10n.themeStyleNeoBrutalist,
    PeerBoltThemePreset.lavenderSoft => l10n.themeStyleNeumorphism,
  };
}

/// Interactive Visual Theme Gallery showing live mini previews of all 12 themes.
class PeerBoltThemeGallery extends StatelessWidget {
  final String selectedThemeId;
  final ValueChanged<String> onSelect;

  const PeerBoltThemeGallery({
    super.key,
    required this.selectedThemeId,
    required this.onSelect,
  });

  @override
  Widget build(BuildContext context) {
    final activePreset = resolveThemePreset(selectedThemeId);
    final cs = Theme.of(context).colorScheme;
    final platformBrightness = MediaQuery.platformBrightnessOf(context);

    return Card(
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Container(
                  width: 38,
                  height: 38,
                  decoration: BoxDecoration(
                    color: cs.primaryContainer,
                    borderRadius: BorderRadius.circular(11),
                  ),
                  child: Icon(Icons.palette_outlined, color: cs.primary, size: 20),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        context.l10n.settingsAppearanceTitle,
                        style: const TextStyle(fontWeight: FontWeight.w700, fontSize: 15),
                      ),
                      Text(
                        '${localizedThemePresetName(context, activePreset)} · ${localizedThemeStyleTag(context, activePreset)}',
                        style: TextStyle(fontSize: 12, color: cs.onSurfaceVariant),
                      ),
                    ],
                  ),
                ),
              ],
            ),
            const SizedBox(height: 12),
            LayoutBuilder(
              builder: (ctx, constraints) {
                final textScale = MediaQuery.textScalerOf(ctx).scale(14);
                final cols = textScale >= 22
                    ? 1
                    : (constraints.maxWidth >= 700
                        ? 4
                        : (constraints.maxWidth >= 460 ? 3 : 2));
                const presets = PeerBoltThemePreset.values;
                final rows = <Widget>[];

                for (int i = 0; i < presets.length; i += cols) {
                  final rowChildren = <Widget>[];
                  for (int c = 0; c < cols; c++) {
                    if (c > 0) rowChildren.add(const SizedBox(width: 10));
                    final idx = i + c;
                    if (idx < presets.length) {
                      final preset = presets[idx];
                      rowChildren.add(
                        Expanded(
                          child: _ThemeGalleryTile(
                            preset: preset,
                            palette: PeerBoltPalette.forPreset(
                              preset,
                              platformBrightness: platformBrightness,
                            ),
                            selected: preset == activePreset,
                            onTap: () => onSelect(preset.id),
                          ),
                        ),
                      );
                    } else {
                      rowChildren.add(const Expanded(child: SizedBox.shrink()));
                    }
                  }
                  if (rows.isNotEmpty) rows.add(const SizedBox(height: 10));
                  rows.add(
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: rowChildren,
                    ),
                  );
                }

                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: rows,
                );
              },
            ),
          ],
        ),
      ),
    );
  }
}

class _ThemeGalleryTile extends StatelessWidget {
  final PeerBoltThemePreset preset;
  final PeerBoltPalette palette;
  final bool selected;
  final VoidCallback onTap;

  const _ThemeGalleryTile({
    required this.preset,
    required this.palette,
    required this.selected,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final pb = context.pbColors;
    final name = localizedThemePresetName(context, preset);
    final styleTag = localizedThemeStyleTag(context, preset);
    final isBrutalistPreview = palette.materialStyle == PeerBoltMaterialStyle.neoBrutalist;
    final isHoloPreview = palette.materialStyle == PeerBoltMaterialStyle.iridescent;

    return Semantics(
      button: true,
      selected: selected,
      label: '$name, $styleTag',
      child: Material(
        color: selected
            ? cs.primaryContainer.withValues(alpha: 0.55)
            : cs.surfaceContainerLow,
        borderRadius: BorderRadius.circular(14),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(14),
          child: Container(
            padding: const EdgeInsets.all(8),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(14),
              border: Border.all(
                color: selected ? cs.primary : pb.borderSubtle,
                width: selected ? 2.0 : 1.0,
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              mainAxisSize: MainAxisSize.min,
              children: [
                // Mini live material swatch
                ClipRRect(
                  borderRadius: BorderRadius.circular(10),
                  child: SizedBox(
                    height: 62,
                    child: Stack(
                      fit: StackFit.expand,
                      children: [
                        if (preset == PeerBoltThemePreset.system)
                          Row(
                            children: [
                              Expanded(child: ColoredBox(color: PeerBoltPalette.light.canvas)),
                              Expanded(child: ColoredBox(color: PeerBoltPalette.dark.canvas)),
                            ],
                          )
                        else
                          PeerBoltAmbientBackdrop(paletteOverride: palette),
                        // Miniature stylized card inside preview
                        Padding(
                          padding: const EdgeInsets.all(7),
                          child: Container(
                            padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 6),
                            decoration: BoxDecoration(
                              color: palette.cardSurface,
                              borderRadius: BorderRadius.circular(
                                isBrutalistPreview ? 5 : 9,
                              ),
                              border: Border.all(
                                color: isHoloPreview
                                    ? palette.brandMid
                                    : palette.borderSubtle,
                                width: isBrutalistPreview ? 1.6 : 1.0,
                              ),
                              boxShadow: isBrutalistPreview
                                  ? [
                                      BoxShadow(
                                        color: palette.cardShadowColor,
                                        offset: const Offset(2.5, 2.5),
                                        blurRadius: 0,
                                      ),
                                    ]
                                  : palette.materialStyle == PeerBoltMaterialStyle.neumorphism
                                      ? [
                                          BoxShadow(
                                            color: palette.specularHighlight,
                                            offset: const Offset(-2, -2),
                                            blurRadius: 4,
                                          ),
                                          BoxShadow(
                                            color: palette.cardShadowColor,
                                            offset: const Offset(2.5, 2.5),
                                            blurRadius: 5,
                                          ),
                                        ]
                                      : const [],
                            ),
                            child: Row(
                              children: [
                                PeerBoltBrandMark(size: 20, paletteOverride: palette),
                                const SizedBox(width: 6),
                                Expanded(
                                  child: Column(
                                    mainAxisAlignment: MainAxisAlignment.center,
                                    crossAxisAlignment: CrossAxisAlignment.start,
                                    children: [
                                      Container(
                                        height: 5,
                                        decoration: BoxDecoration(
                                          color: palette.primary,
                                          borderRadius: BorderRadius.circular(3),
                                        ),
                                      ),
                                      const SizedBox(height: 4),
                                      FractionallySizedBox(
                                        widthFactor: 0.72,
                                        child: Container(
                                          height: 4,
                                          decoration: BoxDecoration(
                                            color: palette.secondary,
                                            borderRadius: BorderRadius.circular(3),
                                          ),
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                        if (selected)
                          Positioned(
                            top: 4,
                            right: 4,
                            child: Container(
                              width: 18,
                              height: 18,
                              decoration: BoxDecoration(
                                color: cs.primary,
                                shape: BoxShape.circle,
                              ),
                              child: Icon(
                                Icons.check_rounded,
                                size: 12,
                                color: cs.onPrimary,
                              ),
                            ),
                          ),
                      ],
                    ),
                  ),
                ),
                const SizedBox(height: 7),
                Text(
                  name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontWeight: FontWeight.w700,
                    fontSize: 12.5,
                    color: cs.onSurface,
                  ),
                ),
                const SizedBox(height: 1),
                Text(
                  styleTag,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 10.5,
                    color: cs.onSurfaceVariant,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
