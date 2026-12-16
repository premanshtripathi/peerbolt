// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/pairing_code.dart';

void main() {
  test('encodes and decodes 6-digit LAN PIN across 41330..41349', () {
    final pin = PairingCode.encodeSixDigitPin('192.168.1.42', 41330);
    expect(pin, isNotNull);
    expect(RegExp(r'^\d{3}-\d{3}$').hasMatch(pin!), isTrue);

    final decoded = PairingCode.decodeSixDigitPin(pin);
    expect(decoded, isNotNull);
    expect(decoded!.hostOctet, 42);
    expect(decoded.port, 41330);

    final resolved = PairingCode.resolveInput(
      pin,
      localIpv4Addrs: const ['192.168.1.10', '127.0.0.1'],
    );
    expect(resolved, isNotNull);
    expect(resolved!.targetAddrs, ['192.168.1.42:41330']);
  });

  test('rejects 6-digit PIN with single-digit typo via checksum', () {
    final pin = PairingCode.encodeSixDigitPin('192.168.1.42', 41331)!;
    final lastDigit = int.parse(pin.substring(pin.length - 1));
    final badPin = '${pin.substring(0, pin.length - 1)}${(lastDigit + 1) % 10}';
    expect(PairingCode.decodeSixDigitPin(badPin), isNull);
  });

  test('encodes and decodes compact cross-subnet PB- code', () {
    final code = PairingCode.encodeCompactCode('10.20.30.40', 53345);
    expect(code, isNotNull);
    expect(code!.startsWith('PB-'), isTrue);

    final resolved = PairingCode.resolveInput(
      code.toLowerCase(),
      localIpv4Addrs: const [],
    );
    expect(resolved, isNotNull);
    expect(resolved!.targetAddrs, ['10.20.30.40:53345']);
  });

  test('passes through direct ip:port, bare IP, and peerbolt:// QR URI', () {
    final ipPort = PairingCode.resolveInput(
      '192.168.1.99:53332',
      localIpv4Addrs: const [],
    );
    expect(ipPort?.targetAddrs, ['192.168.1.99:53332']);

    final bareIp = PairingCode.resolveInput(
      '192.168.1.99',
      localIpv4Addrs: const [],
    );
    expect(bareIp?.targetAddrs, ['192.168.1.99:41330']);

    final qr = PairingCode.resolveInput(
      'peerbolt://j?v=1&ip=192.168.1.99&p=41330',
      localIpv4Addrs: const [],
    );
    expect(qr?.qrUri, 'peerbolt://j?v=1&ip=192.168.1.99&p=41330');
  });

  test('FfiInterfaceInfo.fromJson parses Rust addrs and is_up keys', () {
    final info = FfiInterfaceInfo.fromJson({
      'name': 'wlan0',
      'friendly_name': 'Wi-Fi',
      'link_class': 'Wifi5or6GHz',
      'addrs': ['192.168.1.42', 'fe80::1'],
      'is_up': true,
    });
    expect(info.ipAddresses, ['192.168.1.42', 'fe80::1']);
    expect(info.isExcluded, isFalse);
  });

  test('rejects loopback 127.0.0.1 and link-local IPs in encode & resolve (prevents 002-057 bug)', () {
    expect(PairingCode.isUsableLanIpv4('127.0.0.1'), isFalse);
    expect(PairingCode.isUsableLanIpv4('169.254.10.20'), isFalse);
    expect(PairingCode.isUsableLanIpv4('0.0.0.0'), isFalse);
    expect(PairingCode.encodeSixDigitPin('127.0.0.1', 41330), isNull);
    expect(PairingCode.encodeCompactCode('127.0.0.1', 41330), isNull);
    expect(
      PairingCode.resolveInput('127.0.0.1:41330', localIpv4Addrs: const ['10.21.217.128/21']),
      isNull,
    );
    expect(
      PairingCode.resolveInput('peerbolt://j?v=1&ip=127.0.0.1&p=41330', localIpv4Addrs: const []),
      isNull,
    );
  });

  test('expands 6-digit PIN across /21 campus Wi-Fi subnet with own /24 prioritized first', () {
    final pin = PairingCode.encodeSixDigitPin('10.21.219.42', 41330)!;
    final resolved = PairingCode.resolveInput(
      pin,
      localIpv4Addrs: const ['10.21.217.128/21'],
    );
    expect(resolved, isNotNull);
    expect(resolved!.targetAddrs.length, 8);
    expect(resolved.targetAddrs.first, '10.21.217.42:41330');
    expect(resolved.targetAddrs, contains('10.21.219.42:41330'));
    expect(resolved.targetAddrs, contains('10.21.216.42:41330'));
    expect(resolved.targetAddrs, contains('10.21.223.42:41330'));
  });
}
