/// Ephemeral 6-digit pairing PIN and compact short-code codec for multicast-blocked
/// LANs without a webcam (#18).
///
/// - **6-digit PIN (`XXX-XXX`):** encodes last IPv4 octet (`0..255`) + normative port
///   offset (`53330..53349`, `0..19`) + 2-digit checksum (`00..99`). Resolves against
///   the sender's active local IPv4 `/24` subnet(s).
/// - **Compact code (`SS-XXXXXXXXXX`):** base32-encoded full 4-byte IPv4 + 2-byte port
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
  static const int basePort = 53330;
  static const int maxPortOffset = 19; // 53330..=53349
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

  static int _checksum(int payload) => ((payload * 37) + 17) % 100;

  /// Generates a 6-digit PIN (`XXX-XXX`) for an IPv4 host listening on `53330..=53349`.
  /// Returns `null` if `ip` is not IPv4 or `port` is outside `53330..=53349`.
  static String? encodeSixDigitPin(String ip, int port) {
    final octets = _parseIpv4(ip);
    if (octets == null) return null;
    final offset = port - basePort;
    if (offset < 0 || offset > maxPortOffset) return null;

    final payload = octets[3] * 20 + offset; // 0..5119
    final check = _checksum(payload); // 0..99
    final combined = payload * 100 + check; // 0..511999
    final digits = combined.toString().padLeft(6, '0');
    return '${digits.substring(0, 3)}-${digits.substring(3, 6)}';
  }

  /// Generates a compact cross-subnet code (`SS-...`) encoding full IPv4 + port.
  static String? encodeCompactCode(String ip, int port) {
    final octets = _parseIpv4(ip);
    if (octets == null || port <= 0 || port > 65535) return null;
    final bytes = <int>[
      octets[0],
      octets[1],
      octets[2],
      octets[3],
      (port >> 8) & 0xff,
      port & 0xff,
    ];
    final buf = StringBuffer('SS-');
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

  /// Decodes a compact `SS-...` code back into `ip:port`.
  static String? decodeCompactCode(String raw) {
    final cleaned = raw.trim().toUpperCase();
    if (!cleaned.startsWith('SS-')) return null;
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
    final port = (bytes[4] << 8) | bytes[5];
    if (port <= 0) return null;
    return '${bytes[0]}.${bytes[1]}.${bytes[2]}.${bytes[3]}:$port';
  }

  /// Resolves user input (6-digit PIN, `SS-...` compact code, `ip:port`, or `ss1://...` URI)
  /// into target socket addresses or a QR URI.
  static PairingCodeResult? resolveInput(
    String rawInput, {
    required List<String> localIpv4Addrs,
  }) {
    final trimmed = rawInput.trim();
    if (trimmed.isEmpty) return null;

    if (trimmed.startsWith('ss1://')) {
      return PairingCodeResult(qrUri: trimmed);
    }

    // 1. Compact cross-subnet code (`SS-...`)
    if (trimmed.toUpperCase().startsWith('SS-')) {
      final addr = decodeCompactCode(trimmed);
      if (addr == null) return null;
      return PairingCodeResult(targetAddrs: [addr]);
    }

    // 2. 6-digit LAN PIN (`XXX-XXX` or `XXXXXX`)
    final pin = decodeSixDigitPin(trimmed);
    if (pin != null) {
      final targets = <String>{};
      for (final localIp in localIpv4Addrs) {
        final octets = _parseIpv4(localIp);
        if (octets == null) continue;
        if (octets[0] == 127) continue;
        targets.add('${octets[0]}.${octets[1]}.${octets[2]}.${pin.hostOctet}:${pin.port}');
      }
      if (targets.isEmpty) {
        return null;
      }
      return PairingCodeResult(targetAddrs: targets.toList());
    }

    // 3. Direct IP or ip:port
    final colonIdx = trimmed.lastIndexOf(':');
    if (colonIdx > 0 && trimmed.indexOf(':') == colonIdx) {
      final host = trimmed.substring(0, colonIdx);
      final port = int.tryParse(trimmed.substring(colonIdx + 1));
      if (_parseIpv4(host) != null && port != null && port > 0 && port <= 65535) {
        return PairingCodeResult(targetAddrs: ['$host:$port']);
      }
      return null;
    }

    if (_parseIpv4(trimmed) != null) {
      return PairingCodeResult(targetAddrs: ['$trimmed:$basePort']);
    }

    return null;
  }
}
