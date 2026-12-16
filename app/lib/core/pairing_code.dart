// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

/// Ephemeral 6-digit pairing PIN and compact short-code codec for multicast-blocked
/// LANs without a webcam (#18).
///
/// - **6-digit PIN (`XXX-XXX`):** encodes last IPv4 octet (`0..255`) + normative port
///   offset (`41330..41349`, `0..19`) + 2-digit checksum (`00..99`). Resolves against
///   the sender's active local IPv4 subnet(s) (supporting `/20`..`/24` campus/enterprise
///   Wi-Fi pools by racing up to 16 `/24` blocks, own `/24` first).
/// - **Compact code (`PB-XXXXXXXXXX`):** base32-encoded full 4-byte IPv4 + 2-byte port
///   for cross-subnet or non-standard port fallback.
class PairingCodeResult {
  final List<String> targetAddrs;
  final String? qrUri;

  const PairingCodeResult({
    this.targetAddrs = const [],
    this.qrUri,
  });
}

class PairingCode {
  static const int basePort = 41330;
  static const int maxPortOffset = 19; // 41330..=41349
  static const String _b32 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';

  static List<int>? _parseIpv4(String ip) {
    final parts = ip.trim().split('.');
    if (parts.length != 4) return null;
    final out = <int>[];
    for (final p in parts) {
      final v = int.tryParse(p);
      if (v == null || v < 0 || v > 255) return null;
      out.add(v);
    }
    return out;
  }

  /// Returns true if [ip] is a routable/LAN IPv4 address suitable for peer pairing
  /// (rejects loopback `127.x`, unspecified `0.x`, APIPA `169.254.x`, and multicast `224+`).
  static bool isUsableLanIpv4(String ip) {
    final o = _parseIpv4(ip);
    if (o == null) return false;
    if (o[0] == 0 || o[0] == 127 || o[0] >= 224) return false;
    if (o[0] == 169 && o[1] == 254) return false;
    return true;
  }

  /// Parses an IPv4 address or CIDR (`ip/prefix`, defaulting to `/24`).
  static ({List<int> octets, int prefixLen})? _parseIpv4OrCidr(String raw) {
    final trimmed = raw.trim();
    final slash = trimmed.indexOf('/');
    if (slash < 0) {
      final octets = _parseIpv4(trimmed);
      if (octets == null) return null;
      return (octets: octets, prefixLen: 24);
    }
    final ipPart = trimmed.substring(0, slash);
    final prefixPart = int.tryParse(trimmed.substring(slash + 1));
    final octets = _parseIpv4(ipPart);
    if (octets == null || prefixPart == null || prefixPart < 0 || prefixPart > 32) {
      return null;
    }
    return (octets: octets, prefixLen: prefixPart);
  }

  static int _checksum(int payload) => ((payload * 37) + 17) % 100;

  /// Generates a 6-digit PIN (`XXX-XXX`) for a usable LAN IPv4 host listening on `41330..=41349`.
  /// Returns `null` for loopback/invalid IPs or ports outside `41330..=41349`.
  static String? encodeSixDigitPin(String ip, int port) {
    if (!isUsableLanIpv4(ip)) return null;
    final octets = _parseIpv4(ip)!;
    final offset = port - basePort;
    if (offset < 0 || offset > maxPortOffset) return null;

    final payload = octets[3] * 20 + offset; // 0..5119
    final check = _checksum(payload); // 0..99
    final combined = payload * 100 + check; // 0..511999
    final digits = combined.toString().padLeft(6, '0');
    return '${digits.substring(0, 3)}-${digits.substring(3, 6)}';
  }

  /// Generates a compact cross-subnet code (`PB-...`) encoding full usable LAN IPv4 + port.
  static String? encodeCompactCode(String ip, int port) {
    if (!isUsableLanIpv4(ip)) return null;
    final octets = _parseIpv4(ip)!;
    if (port <= 0 || port > 65535) return null;
    final bytes = <int>[
      octets[0],
      octets[1],
      octets[2],
      octets[3],
      (port >> 8) & 0xff,
      port & 0xff,
    ];
    final buf = StringBuffer('PB-');
    int acc = 0;
    int bits = 0;
    for (final b in bytes) {
      acc = (acc << 8) | b;
      bits += 8;
      while (bits >= 5) {
        bits -= 5;
        buf.write(_b32[(acc >> bits) & 0x1f]);
      }
    }
    if (bits > 0) {
      buf.write(_b32[(acc << (5 - bits)) & 0x1f]);
    }
    return buf.toString();
  }

  /// Decodes a 6-digit PIN into `(hostOctet, port)` after verifying the 2-digit checksum.
  static ({int hostOctet, int port})? decodeSixDigitPin(String raw) {
    final digits = raw.replaceAll(RegExp(r'[\s\-]'), '');
    if (digits.length != 6 || !RegExp(r'^\d{6}$').hasMatch(digits)) {
      return null;
    }
    final combined = int.parse(digits);
    final payload = combined ~/ 100;
    final check = combined % 100;
    if (payload > 255 * 20 + maxPortOffset) return null;
    if (_checksum(payload) != check) return null;

    final hostOctet = payload ~/ 20;
    final port = basePort + (payload % 20);
    return (hostOctet: hostOctet, port: port);
  }

  /// Decodes a compact `PB-...` code back into `ip:port` (rejecting loopback/invalid IPs).
  static String? decodeCompactCode(String raw) {
    final cleaned = raw.trim().toUpperCase();
    if (!cleaned.startsWith('PB-')) return null;
    final body = cleaned.substring(3).replaceAll(RegExp(r'[\s\-]'), '');
    if (body.length < 10) return null;

    final bytes = <int>[];
    int acc = 0;
    int bits = 0;
    for (int i = 0; i < body.length; i++) {
      final idx = _b32.indexOf(body[i]);
      if (idx < 0) return null;
      acc = (acc << 5) | idx;
      bits += 5;
      if (bits >= 8) {
        bits -= 8;
        bytes.add((acc >> bits) & 0xff);
      }
    }
    if (bytes.length < 6) return null;
    final ip = '${bytes[0]}.${bytes[1]}.${bytes[2]}.${bytes[3]}';
    final port = (bytes[4] << 8) | bytes[5];
    if (!isUsableLanIpv4(ip) || port <= 0) return null;
    return '$ip:$port';
  }

  /// Resolves user input (6-digit PIN, `PB-...` compact code, `ip:port`, or `peerbolt://...` URI)
  /// into target socket addresses or a QR URI.
  ///
  /// [localIpv4Addrs] accepts either bare IPv4 strings (`192.168.1.10`) or CIDR strings
  /// (`10.21.217.128/21`). For `/20`..`/23` subnets (up to 16 `/24` blocks), 6-digit PINs
  /// expand across all `/24` blocks in the subnet with the local `/24` ordered first.
  static PairingCodeResult? resolveInput(
    String rawInput, {
    required List<String> localIpv4Addrs,
  }) {
    final trimmed = rawInput.trim();
    if (trimmed.isEmpty) return null;

    if (trimmed.startsWith('peerbolt://')) {
      final parsedUri = Uri.tryParse(trimmed);
      final qrIp = parsedUri?.queryParameters['ip'];
      if (qrIp != null && !isUsableLanIpv4(qrIp)) {
        return null;
      }
      return PairingCodeResult(qrUri: trimmed);
    }

    // 1. Compact cross-subnet code (`PB-...`)
    if (trimmed.toUpperCase().startsWith('PB-')) {
      final addr = decodeCompactCode(trimmed);
      if (addr == null) return null;
      return PairingCodeResult(targetAddrs: [addr]);
    }

    // 2. 6-digit LAN PIN (`XXX-XXX` or `XXXXXX`)
    final pin = decodeSixDigitPin(trimmed);
    if (pin != null) {
      final targets = <String>{};
      final ownIps = <String>{};
      final parsedLocals = <({List<int> octets, int prefixLen})>[];

      for (final localEntry in localIpv4Addrs) {
        final parsed = _parseIpv4OrCidr(localEntry);
        if (parsed == null) continue;
        final ipStr =
            '${parsed.octets[0]}.${parsed.octets[1]}.${parsed.octets[2]}.${parsed.octets[3]}';
        if (!isUsableLanIpv4(ipStr)) continue;
        ownIps.add(ipStr);
        parsedLocals.add(parsed);
      }

      // First pass: sender's own /24 block(s) for lowest latency
      for (final local in parsedLocals) {
        final candIp =
            '${local.octets[0]}.${local.octets[1]}.${local.octets[2]}.${pin.hostOctet}';
        if (!ownIps.contains(candIp)) {
          targets.add('$candIp:${pin.port}');
        }
      }

      // Second pass: expand across `/20`..`/23` subnets (2..16 `/24` blocks) for campus Wi-Fi
      for (final local in parsedLocals) {
        if (local.prefixLen >= 20 && local.prefixLen < 24) {
          final blockCount = 1 << (24 - local.prefixLen); // 2..16
          final baseThird = local.octets[2] & ~(blockCount - 1);
          for (int offset = 0; offset < blockCount; offset++) {
            final third = baseThird + offset;
            final candIp = '${local.octets[0]}.${local.octets[1]}.$third.${pin.hostOctet}';
            if (!ownIps.contains(candIp)) {
              targets.add('$candIp:${pin.port}');
            }
          }
        }
      }

      if (targets.isEmpty) {
        return null;
      }
      return PairingCodeResult(targetAddrs: targets.toList());
    }

    // 3. Direct IP or ip:port (reject loopback/invalid IPs so we never self-dial 127.0.0.1)
    final colonIdx = trimmed.lastIndexOf(':');
    if (colonIdx > 0 && trimmed.indexOf(':') == colonIdx) {
      final host = trimmed.substring(0, colonIdx);
      final port = int.tryParse(trimmed.substring(colonIdx + 1));
      if (isUsableLanIpv4(host) && port != null && port > 0 && port <= 65535) {
        return PairingCodeResult(targetAddrs: ['$host:$port']);
      }
      return null;
    }

    if (isUsableLanIpv4(trimmed)) {
      return PairingCodeResult(targetAddrs: ['$trimmed:$basePort']);
    }

    return null;
  }
}
