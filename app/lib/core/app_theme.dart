// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';

/// Semantic color tokens derived from PeerBolt's brand identity (#0D47A1 -> #1976D2 -> #00ACC1).
@immutable
class PeerBoltPalette extends ThemeExtension<PeerBoltPalette> {
  final Color brandStart;
  final Color brandMid;
  final Color brandEnd;
  final Color canvas;
  final Color navSurface;
  final Color cardSurface;
  final Color borderSubtle;
  final Color success;
  final Color successSoft;
  final Color warning;
  final Color warningSoft;
  final Color info;
  final Color infoSoft;

  const PeerBoltPalette({
    required this.brandStart,
    required this.brandMid,
    required this.brandEnd,
    required this.canvas,
    required this.navSurface,
    required this.cardSurface,
    required this.borderSubtle,
    required this.success,
    required this.successSoft,
    required this.warning,
    required this.warningSoft,
    required this.info,
    required this.infoSoft,
  });

  static const PeerBoltPalette light = PeerBoltPalette(
    brandStart: Color(0xFF0D47A1),
    brandMid: Color(0xFF1976D2),
    brandEnd: Color(0xFF00ACC1),
    canvas: Color(0xFFF3F6FA),
    navSurface: Color(0xFFFAFBFD),
    cardSurface: Color(0xFFFFFFFF),
    borderSubtle: Color(0xFFDCE5F0),
    success: Color(0xFF15803D),
    successSoft: Color(0xFFE7F6EC),
    warning: Color(0xFFB45309),
    warningSoft: Color(0xFFFEF3C7),
    info: Color(0xFF0284C7),
    infoSoft: Color(0xFFE0F2FE),
  );

  static const PeerBoltPalette dark = PeerBoltPalette(
    brandStart: Color(0xFF1565C0),
    brandMid: Color(0xFF2196F3),
    brandEnd: Color(0xFF26C6DA),
    canvas: Color(0xFF0B1018),
    navSurface: Color(0xFF0F1622),
    cardSurface: Color(0xFF121B28),
    borderSubtle: Color(0xFF223044),
    success: Color(0xFF4ADE80),
    successSoft: Color(0xFF122C20),
    warning: Color(0xFFFBBF24),
    warningSoft: Color(0xFF2D2310),
    info: Color(0xFF38BDF8),
    infoSoft: Color(0xFF102736),
  );

  LinearGradient get brandGradient => LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: [brandStart, brandMid, brandEnd],
        stops: const [0.0, 0.55, 1.0],
      );

  @override
  PeerBoltPalette copyWith({
    Color? brandStart,
    Color? brandMid,
    Color? brandEnd,
    Color? canvas,
    Color? navSurface,
    Color? cardSurface,
    Color? borderSubtle,
    Color? success,
    Color? successSoft,
    Color? warning,
    Color? warningSoft,
    Color? info,
    Color? infoSoft,
  }) {
    return PeerBoltPalette(
      brandStart: brandStart ?? this.brandStart,
      brandMid: brandMid ?? this.brandMid,
      brandEnd: brandEnd ?? this.brandEnd,
      canvas: canvas ?? this.canvas,
      navSurface: navSurface ?? this.navSurface,
      cardSurface: cardSurface ?? this.cardSurface,
      borderSubtle: borderSubtle ?? this.borderSubtle,
      success: success ?? this.success,
      successSoft: successSoft ?? this.successSoft,
      warning: warning ?? this.warning,
      warningSoft: warningSoft ?? this.warningSoft,
      info: info ?? this.info,
      infoSoft: infoSoft ?? this.infoSoft,
    );
  }

  @override
  PeerBoltPalette lerp(ThemeExtension<PeerBoltPalette>? other, double t) {
    if (other is! PeerBoltPalette) return this;
    return PeerBoltPalette(
      brandStart: Color.lerp(brandStart, other.brandStart, t)!,
      brandMid: Color.lerp(brandMid, other.brandMid, t)!,
      brandEnd: Color.lerp(brandEnd, other.brandEnd, t)!,
      canvas: Color.lerp(canvas, other.canvas, t)!,
      navSurface: Color.lerp(navSurface, other.navSurface, t)!,
      cardSurface: Color.lerp(cardSurface, other.cardSurface, t)!,
      borderSubtle: Color.lerp(borderSubtle, other.borderSubtle, t)!,
      success: Color.lerp(success, other.success, t)!,
      successSoft: Color.lerp(successSoft, other.successSoft, t)!,
      warning: Color.lerp(warning, other.warning, t)!,
      warningSoft: Color.lerp(warningSoft, other.warningSoft, t)!,
      info: Color.lerp(info, other.info, t)!,
      infoSoft: Color.lerp(infoSoft, other.infoSoft, t)!,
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

/// Builds PeerBolt's cohesive Material 3 theme for both desktop and mobile clients.
ThemeData buildPeerBoltTheme(Brightness brightness) {
  final isDark = brightness == Brightness.dark;
  final palette = isDark ? PeerBoltPalette.dark : PeerBoltPalette.light;
  final base = ColorScheme.fromSeed(
    seedColor: const Color(0xFF1976D2),
    brightness: brightness,
  );

  final scheme = base.copyWith(
    primary: isDark ? const Color(0xFF58A6FF) : const Color(0xFF1565C0),
    onPrimary: isDark ? const Color(0xFF061B33) : Colors.white,
    primaryContainer: isDark ? const Color(0xFF132F4C) : const Color(0xFFE0EEFF),
    onPrimaryContainer: isDark ? const Color(0xFFCFE4FF) : const Color(0xFF0B3A75),
    secondary: isDark ? const Color(0xFF26C6DA) : const Color(0xFF00838F),
    onSecondary: isDark ? const Color(0xFF042228) : Colors.white,
    secondaryContainer: isDark ? const Color(0xFF103039) : const Color(0xFFDDF4F7),
    onSecondaryContainer: isDark ? const Color(0xFFB5EEF5) : const Color(0xFF004F58),
    surface: palette.canvas,
    surfaceContainerLowest: palette.cardSurface,
    surfaceContainerLow: isDark ? const Color(0xFF101824) : const Color(0xFFF8FAFD),
    surfaceContainer: isDark ? const Color(0xFF152030) : const Color(0xFFEEF3F9),
    surfaceContainerHigh: isDark ? const Color(0xFF1B283B) : const Color(0xFFE6EDF6),
    surfaceContainerHighest: isDark ? const Color(0xFF223248) : const Color(0xFFDDE6F2),
    outlineVariant: palette.borderSubtle,
  );

  final buttonShape = RoundedRectangleBorder(
    borderRadius: BorderRadius.circular(12),
  );

  return ThemeData(
    useMaterial3: true,
    brightness: brightness,
    colorScheme: scheme,
    scaffoldBackgroundColor: palette.canvas,
    extensions: <ThemeExtension<dynamic>>[palette],
    appBarTheme: AppBarTheme(
      centerTitle: false,
      elevation: 0,
      scrolledUnderElevation: 0,
      backgroundColor: palette.canvas,
      surfaceTintColor: Colors.transparent,
      foregroundColor: scheme.onSurface,
      titleTextStyle: TextStyle(
        fontSize: 19,
        fontWeight: FontWeight.w700,
        letterSpacing: -0.25,
        color: scheme.onSurface,
      ),
    ),
    cardTheme: CardThemeData(
      elevation: 0,
      color: palette.cardSurface,
      surfaceTintColor: Colors.transparent,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(16),
        side: BorderSide(color: palette.borderSubtle),
      ),
    ),
    dialogTheme: DialogThemeData(
      elevation: 0,
      backgroundColor: palette.cardSurface,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(20),
        side: BorderSide(color: palette.borderSubtle),
      ),
    ),
    bottomSheetTheme: BottomSheetThemeData(
      elevation: 0,
      backgroundColor: palette.cardSurface,
      surfaceTintColor: Colors.transparent,
      showDragHandle: true,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(22)),
      ),
    ),
    tabBarTheme: TabBarThemeData(
      labelColor: scheme.primary,
      unselectedLabelColor: scheme.onSurfaceVariant,
      indicatorColor: scheme.primary,
      dividerColor: palette.borderSubtle,
      labelStyle: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13.5),
      unselectedLabelStyle: const TextStyle(fontWeight: FontWeight.w500, fontSize: 13.5),
    ),
    navigationRailTheme: NavigationRailThemeData(
      backgroundColor: palette.navSurface,
      indicatorColor: scheme.primary.withValues(alpha: isDark ? 0.20 : 0.12),
      indicatorShape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(12),
      ),
      selectedIconTheme: IconThemeData(color: scheme.primary, size: 22),
      unselectedIconTheme: IconThemeData(color: scheme.onSurfaceVariant, size: 22),
      selectedLabelTextStyle: TextStyle(
        color: scheme.primary,
        fontWeight: FontWeight.w600,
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
      indicatorColor: scheme.primary.withValues(alpha: isDark ? 0.22 : 0.13),
      indicatorShape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
      ),
      iconTheme: WidgetStateProperty.resolveWith((states) {
        final selected = states.contains(WidgetState.selected);
        return IconThemeData(
          color: selected ? scheme.primary : scheme.onSurfaceVariant,
          size: 22,
        );
      }),
      labelTextStyle: WidgetStateProperty.resolveWith((states) {
        final selected = states.contains(WidgetState.selected);
        return TextStyle(
          color: selected ? scheme.primary : scheme.onSurfaceVariant,
          fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
          fontSize: 12,
        );
      }),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStatePropertyAll(
          RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
        ),
        side: WidgetStatePropertyAll(BorderSide(color: palette.borderSubtle)),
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
                ? FontWeight.w600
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
        elevation: 0,
        backgroundColor: scheme.primary,
        foregroundColor: scheme.onPrimary,
        shape: buttonShape,
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 11),
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        shape: buttonShape,
        side: BorderSide(color: palette.borderSubtle),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        shape: buttonShape,
        textStyle: const TextStyle(fontWeight: FontWeight.w600),
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: scheme.surfaceContainerLow,
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(12),
        borderSide: BorderSide(color: palette.borderSubtle),
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(12),
        borderSide: BorderSide(color: palette.borderSubtle),
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(12),
        borderSide: BorderSide(color: scheme.primary, width: 1.6),
      ),
      contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
    ),
    snackBarTheme: SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
    ),
    popupMenuTheme: PopupMenuThemeData(
      elevation: 4,
      color: palette.cardSurface,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: BorderSide(color: palette.borderSubtle),
      ),
    ),
    dividerTheme: DividerThemeData(
      color: palette.borderSubtle,
      thickness: 1,
      space: 1,
    ),
    chipTheme: ChipThemeData(
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
      side: BorderSide(color: palette.borderSubtle),
    ),
    listTileTheme: ListTileThemeData(
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
    ),
  );
}

/// Resolves persisted `themeMode` preference (`system` | `light` | `dark`).
ThemeMode resolveAppThemeMode(String code) {
  switch (code.trim().toLowerCase()) {
    case 'light':
      return ThemeMode.light;
    case 'dark':
      return ThemeMode.dark;
    default:
      return ThemeMode.system;
  }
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

/// Resolution-independent PeerBolt emblem matching `assets/brand/peerbolt_icon.svg`.
class PeerBoltBrandMark extends StatelessWidget {
  final double size;

  const PeerBoltBrandMark({super.key, this.size = 32});

  @override
  Widget build(BuildContext context) {
    final palette = context.pbColors;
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
