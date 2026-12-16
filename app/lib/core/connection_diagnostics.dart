// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import '../bridge_generated/models.dart';

/// Structured root-cause classification for probe-based connection diagnosis (#41d / C3).
enum ConnectionDiagnosisCode {
  reachable,
  multicastBlocked,
  firewallBlocked,
  apClientIsolation,
  subnetMismatch,
  hiddenOrRejected,
  noLocalNetwork,
  unknownError,
}

/// Actionable diagnosis report showing both devices' IP/subnet and root cause (#41d / C3).
class ConnectionDiagnosis {
  final ConnectionDiagnosisCode code;
  final String title;
  final String summary;
  final String actionHint;
  final List<String> localSubnets;
  final String targetEndpoint;
  final int? rttMs;
  final String? peerName;

  const ConnectionDiagnosis({
    required this.code,
    required this.title,
    required this.summary,
    required this.actionHint,
    required this.localSubnets,
    required this.targetEndpoint,
    this.rttMs,
    this.peerName,
  });

  bool get isHealthy =>
      code == ConnectionDiagnosisCode.reachable ||
      code == ConnectionDiagnosisCode.multicastBlocked;
}

/// Parses an IPv4 dotted-quad into a 32-bit unsigned int, or null if invalid.
int? parseIpv4ToUint32(String ip) {
  final parts = ip.trim().split('.');
  if (parts.length != 4) return null;
  int out = 0;
  for (final part in parts) {
    final v = int.tryParse(part);
    if (v == null || v < 0 || v > 255) return null;
    out = (out << 8) | v;
  }
  return out;
}

/// Extracts the bare host/IP from `ip:port` or `[ipv6]:port`.
String extractHostFromEndpoint(String endpoint) {
  final trimmed = endpoint.trim();
  if (trimmed.startsWith('[')) {
    final end = trimmed.indexOf(']');
    if (end > 1) return trimmed.substring(1, end);
  }
  final colon = trimmed.lastIndexOf(':');
  if (colon > 0 && trimmed.indexOf(':') == colon) {
    return trimmed.substring(0, colon);
  }
  return trimmed;
}

/// Returns true if [remoteIp] belongs to the same IPv4 subnet as any entry in [localCidrs].
/// Entries without a `/prefix` default to `/24`.
bool isInAnyLocalIpv4Subnet(List<String> localCidrs, String remoteIp) {
  final remoteVal = parseIpv4ToUint32(remoteIp);
  if (remoteVal == null) return false;

  for (final entry in localCidrs) {
    final parts = entry.trim().split('/');
    final localVal = parseIpv4ToUint32(parts.first);
    if (localVal == null) continue;
    final prefix = parts.length > 1 ? (int.tryParse(parts[1]) ?? 24) : 24;
    final clamped = prefix.clamp(0, 32);
    final mask = clamped == 0 ? 0 : (0xFFFFFFFF << (32 - clamped)) & 0xFFFFFFFF;
    if ((localVal & mask) == (remoteVal & mask)) {
      return true;
    }
  }
  return false;
}

/// Classifies a `probePeer` outcome + local subnet + LAN discovery state into
/// an exact, actionable root-cause diagnosis (#41d / C3).
ConnectionDiagnosis diagnosePeerConnection({
  required List<String> localCidrs,
  required String targetEndpoint,
  required bool discoveredViaLan,
  FfiPeerProbeResult? probeResult,
  String? probeError,
}) {
  final targetIp = extractHostFromEndpoint(targetEndpoint);

  if (localCidrs.isEmpty) {
    return ConnectionDiagnosis(
      code: ConnectionDiagnosisCode.noLocalNetwork,
      title: 'No Local Wi-Fi / LAN Detected',
      summary: 'This device has no usable local LAN IPv4 address.',
      actionHint: 'Connect to Wi-Fi, Ethernet, or a phone Hotspot and retry.',
      localSubnets: localCidrs,
      targetEndpoint: targetEndpoint,
    );
  }

  if (probeResult != null) {
    if (!discoveredViaLan) {
      return ConnectionDiagnosis(
        code: ConnectionDiagnosisCode.multicastBlocked,
        title: 'Direct TCP Works (Multicast Blocked)',
        summary:
            'Reached ${probeResult.displayName ?? probeResult.resolvedAddr} in ${probeResult.rttMs} ms, '
            'but this network blocks mDNS/UDP discovery.',
        actionHint:
            'Use QR Code, 6-digit PIN, or Direct IP — transfers will run at full speed.',
        localSubnets: localCidrs,
        targetEndpoint: probeResult.resolvedAddr,
        rttMs: probeResult.rttMs,
        peerName: probeResult.displayName,
      );
    }
    return ConnectionDiagnosis(
      code: ConnectionDiagnosisCode.reachable,
      title: 'Connection Healthy',
      summary:
          'Peer ${probeResult.displayName ?? probeResult.resolvedAddr} responded in ${probeResult.rttMs} ms.',
      actionHint: 'Ready to pair or transfer files.',
      localSubnets: localCidrs,
      targetEndpoint: probeResult.resolvedAddr,
      rttMs: probeResult.rttMs,
      peerName: probeResult.displayName,
    );
  }

  final errLower = (probeError ?? '').toLowerCase();
  final sameSubnet = isInAnyLocalIpv4Subnet(localCidrs, targetIp);

  // 1. Visibility Hidden or explicit rejection
  if (errLower.contains('hidden') ||
      errLower.contains('eof') ||
      errLower.contains('reset by peer')) {
    return ConnectionDiagnosis(
      code: ConnectionDiagnosisCode.hiddenOrRejected,
      title: 'Peer Rejected Probe (Visibility Hidden?)',
      summary:
          'TCP reached $targetEndpoint, but the remote app closed the handshake.',
      actionHint:
          'Set Visibility on the receiving device to Everyone (or pair once for Trusted Only).',
      localSubnets: localCidrs,
      targetEndpoint: targetEndpoint,
    );
  }

  // 2. UDP beacon seen + TCP failed, or explicit TCP Connection Refused -> Firewall
  if (discoveredViaLan ||
      errLower.contains('refused') ||
      errLower.contains('econnrefused')) {
    return ConnectionDiagnosis(
      code: ConnectionDiagnosisCode.firewallBlocked,
      title: 'Firewall Blocking TCP Port',
      summary: discoveredViaLan
          ? 'Peer was seen via LAN discovery, but direct TCP to $targetEndpoint was blocked.'
          : 'TCP connection to $targetEndpoint was refused.',
      actionHint:
          'Allow PeerBolt TCP ports 41330–41349 in Windows Defender / Linux UFW / firewalld and ensure the app is open on the other device.',
      localSubnets: localCidrs,
      targetEndpoint: targetEndpoint,
    );
  }

  // 3. Different IPv4 subnet -> Different Wi-Fi / VLAN / Guest network
  if (parseIpv4ToUint32(targetIp) != null && !sameSubnet) {
    return ConnectionDiagnosis(
      code: ConnectionDiagnosisCode.subnetMismatch,
      title: 'Different Subnet / Network',
      summary:
          'This device (${localCidrs.first}) and target ($targetIp) are on different subnets.',
      actionHint:
          'Connect both devices to the exact same Wi-Fi network (not Guest vs. Main) or use Direct Hotspot.',
      localSubnets: localCidrs,
      targetEndpoint: targetEndpoint,
    );
  }

  // 4. Same subnet + TCP timeout/unreachable -> Router AP Client Isolation
  if (sameSubnet &&
      (errLower.contains('timed out') ||
          errLower.contains('timeout') ||
          errLower.contains('unreachable') ||
          errLower.contains('no route'))) {
    return ConnectionDiagnosis(
      code: ConnectionDiagnosisCode.apClientIsolation,
      title: 'AP Client Isolation Likely',
      summary:
          'Both devices are on the same subnet (${localCidrs.first}), but TCP to $targetEndpoint timed out.',
      actionHint:
          'This router/campus Wi-Fi isolates clients from each other. Tap Create Direct Hotspot (Android) or connect via USB tether.',
      localSubnets: localCidrs,
      targetEndpoint: targetEndpoint,
    );
  }

  return ConnectionDiagnosis(
    code: ConnectionDiagnosisCode.unknownError,
    title: 'Peer Unreachable',
    summary: probeError?.trim().isNotEmpty == true
        ? probeError!.trim()
        : 'Could not reach $targetEndpoint.',
    actionHint:
        'Verify the IP/port, confirm PeerBolt is open on the other device, or try Direct Hotspot.',
    localSubnets: localCidrs,
    targetEndpoint: targetEndpoint,
  );
}

/// Escapes special characters (`\`, `;`, `,`, `:`, `"`) for standard `WIFI:` QR payloads (#41d / C7).
String _escapeWifiQrField(String value) => value
    .replaceAll(r'\', r'\\')
    .replaceAll(';', r'\;')
    .replaceAll(',', r'\,')
    .replaceAll(':', r'\:')
    .replaceAll('"', r'\"');

/// Formats a standard ZXing `WIFI:` QR payload so any phone or laptop camera can join
/// an Android `LocalOnlyHotspot` directly (#41d / C7-Android).
String formatStandardWifiQr({
  required String ssid,
  required String passphrase,
  String security = 'wpa2',
}) {
  final secLower = security.toLowerCase();
  final type = (secLower == 'open' || secLower == 'nopass' || passphrase.isEmpty)
      ? 'nopass'
      : 'WPA';
  final escapedSsid = _escapeWifiQrField(ssid);
  final escapedPass = _escapeWifiQrField(passphrase);
  if (type == 'nopass') {
    return 'WIFI:T:nopass;S:$escapedSsid;;';
  }
  return 'WIFI:T:$type;S:$escapedSsid;P:$escapedPass;;';
}
