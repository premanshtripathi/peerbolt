// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import '../bridge_generated/models.dart';

/// Live radio & interface telemetry sampled from Android `WifiInfo` (or future OS providers) (#41d / C1).
/// Never stores SSID or BSSID to preserve privacy in history & diagnostics exports.
class WifiLinkTelemetry {
  final int? rssiDbm;
  final int? frequencyMhz;
  final String? band;
  final int? linkSpeedMbps;
  final String? wifiStandard;
  final String? interfaceName;
  final bool isDirect;

  const WifiLinkTelemetry({
    this.rssiDbm,
    this.frequencyMhz,
    this.band,
    this.linkSpeedMbps,
    this.wifiStandard,
    this.interfaceName,
    this.isDirect = false,
  });

  bool get hasAnyMetric =>
      rssiDbm != null ||
      frequencyMhz != null ||
      band != null ||
      linkSpeedMbps != null ||
      wifiStandard != null ||
      (interfaceName != null && interfaceName!.isNotEmpty);

  /// Compact badge label like `"Wi-Fi 6 · 5 GHz"` or `"2.4 GHz"`.
  String? get radioSummary {
    final parts = <String>[];
    if (wifiStandard != null && wifiStandard!.isNotEmpty) {
      parts.add(wifiStandard!);
    }
    if (band != null && band!.isNotEmpty) {
      parts.add(band!);
    }
    return parts.isEmpty ? null : parts.join(' · ');
  }

  /// Human-readable signal strength quality label alongside dBm.
  String? get signalLabel {
    if (rssiDbm == null) return null;
    final rssi = rssiDbm!;
    final tier = rssi >= -55
        ? 'Excellent'
        : rssi >= -67
            ? 'Good'
            : rssi >= -75
                ? 'Fair'
                : 'Weak';
    return '$rssi dBm ($tier)';
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
        if (rssiDbm != null) 'rssiDbm': rssiDbm,
        if (frequencyMhz != null) 'frequencyMhz': frequencyMhz,
        if (band != null) 'band': band,
        if (linkSpeedMbps != null) 'linkSpeedMbps': linkSpeedMbps,
        if (wifiStandard != null) 'wifiStandard': wifiStandard,
        if (interfaceName != null) 'interfaceName': interfaceName,
        'isDirect': isDirect,
      };

  static WifiLinkTelemetry? fromJson(dynamic raw) {
    if (raw is! Map) return null;
    final m = Map<String, dynamic>.from(raw);
    final t = WifiLinkTelemetry(
      rssiDbm: (m['rssiDbm'] as num?)?.toInt(),
      frequencyMhz: (m['frequencyMhz'] as num?)?.toInt(),
      band: m['band'] as String?,
      linkSpeedMbps: (m['linkSpeedMbps'] as num?)?.toInt(),
      wifiStandard: m['wifiStandard'] as String?,
      interfaceName: m['interfaceName'] as String?,
      isDirect: m['isDirect'] as bool? ?? false,
    );
    return t.hasAnyMetric ? t : null;
  }
}

/// Severity level for proactive link intelligence hints (#41d / C2).
enum SmartLinkHintSeverity { info, warning }

/// Actionable single-line hint surfaced during active transfers when link conditions degrade (#41d / C2).
class SmartLinkHint {
  final String code;
  final SmartLinkHintSeverity severity;
  final String message;

  const SmartLinkHint({
    required this.code,
    required this.severity,
    required this.message,
  });
}

/// Returns a topology badge ("Direct Hotspot", "Direct Cable", "Direct USB", or "Via Router") (#41d / F6).
String describePathTopology(FfiPathStat path, {WifiLinkTelemetry? wifi}) {
  if (wifi?.isDirect == true) return 'Direct Link';
  switch (path.class_) {
    case FfiLinkClass.thunderboltOrUsb4:
      return 'Direct Cable';
    case FfiLinkClass.usbTether:
      return 'Direct USB';
    case FfiLinkClass.wifiDirectOrP2p:
      return 'Direct Hotspot';
    case FfiLinkClass.wiredEthernet2_5GPlus:
    case FfiLinkClass.wiredEthernet1G:
      return 'Wired LAN';
    case FfiLinkClass.wifi5or6GHz:
    case FfiLinkClass.wifi2_4GHzOrFastEthernet:
      return 'Via Router';
  }
}

/// Formats link class with explicit 10 GbE vs 2.5G+ vs Thunderbolt/USB4 split (#41d / C1).
String formatLinkClassLabel(FfiPathStat path) {
  if (path.class_ == FfiLinkClass.wiredEthernet2_5GPlus &&
      path.speedBps >= 8000000000) {
    return '10 GbE';
  }
  return path.class_.displayName;
}

/// Evaluates active path + live Wi-Fi radio telemetry to surface at most one
/// high-signal actionable hint without crying wolf (#41d / C2, C5).
SmartLinkHint? evaluateSmartLinkHint({
  required List<FfiPathStat> paths,
  WifiLinkTelemetry? wifi,
  double? currentSpeedMBps,
}) {
  // 1. Weak Wi-Fi signal (RSSI < -70 dBm)
  if (wifi?.rssiDbm != null && wifi!.rssiDbm! < -70) {
    return SmartLinkHint(
      code: 'weak_rssi',
      severity: SmartLinkHintSeverity.warning,
      message:
          'Weak Wi-Fi signal (${wifi.rssiDbm} dBm) — move closer to the router or use Direct Hotspot.',
    );
  }

  // 2. 2.4 GHz Wi-Fi cap
  final is24Ghz = wifi?.band == '2.4 GHz' ||
      paths.any((p) => p.class_ == FfiLinkClass.wifi2_4GHzOrFastEthernet);
  if (is24Ghz) {
    return const SmartLinkHint(
      code: 'band_2_4ghz',
      severity: SmartLinkHintSeverity.warning,
      message:
          '2.4 GHz link detected (~5–12 MB/s ceiling) — switch to 5/6 GHz Wi-Fi or Direct Hotspot for faster speeds.',
    );
  }

  // 3. Router throughput far below advertised PHY link rate
  if (wifi != null &&
      !wifi.isDirect &&
      wifi.linkSpeedMbps != null &&
      wifi.linkSpeedMbps! >= 400 &&
      currentSpeedMBps != null &&
      currentSpeedMBps >= 1.0) {
    final observedMbps = currentSpeedMBps * 8.0;
    if (observedMbps < wifi.linkSpeedMbps! * 0.18) {
      return SmartLinkHint(
        code: 'router_bottleneck',
        severity: SmartLinkHintSeverity.info,
        message:
            'Router throughput (${observedMbps.toStringAsFixed(0)} Mbps) is well below your ${wifi.linkSpeedMbps} Mbps Wi-Fi link — try Direct Hotspot or USB tether.',
      );
    }
  }

  return null;
}
