import 'package:flutter_test/flutter_test.dart';
import 'package:secureshare/core/pairing_code.dart';

void main() {
  test('encodes and decodes 6-digit LAN PIN across 53330..53349', () {
    final pin = PairingCode.encodeSixDigitPin('192.168.1.42', 53330);
    expect(pin, isNotNull);
    expect(RegExp(r'^\d{3}-\d{3}$').hasMatch(pin!), isTrue);

    final decoded = PairingCode.decodeSixDigitPin(pin);
    expect(decoded, isNotNull);
    expect(decoded!.hostOctet, 42);
    expect(decoded.port, 53330);

    final resolved = PairingCode.resolveInput(
      pin,
      localIpv4Addrs: const ['192.168.1.10', '127.0.0.1'],
    );
    expect(resolved, isNotNull);
    expect(resolved!.targetAddrs, ['192.168.1.42:53330']);
  });

  test('rejects 6-digit PIN with single-digit typo via checksum', () {
    final pin = PairingCode.encodeSixDigitPin('192.168.1.42', 53331)!;
    final lastDigit = int.parse(pin.substring(pin.length - 1));
    final badPin = '${pin.substring(0, pin.length - 1)}${(lastDigit + 1) % 10}';
    expect(PairingCode.decodeSixDigitPin(badPin), isNull);
  });

  test('encodes and decodes compact cross-subnet SS- code', () {
    final code = PairingCode.encodeCompactCode('10.20.30.40', 53345);
    expect(code, isNotNull);
    expect(code!.startsWith('SS-'), isTrue);

    final resolved = PairingCode.resolveInput(
      code.toLowerCase(),
      localIpv4Addrs: const [],
    );
    expect(resolved, isNotNull);
    expect(resolved!.targetAddrs, ['10.20.30.40:53345']);
  });

  test('passes through direct ip:port, bare IP, and ss1:// QR URI', () {
    final ipPort = PairingCode.resolveInput(
      '192.168.1.99:53332',
      localIpv4Addrs: const [],
    );
    expect(ipPort?.targetAddrs, ['192.168.1.99:53332']);

    final bareIp = PairingCode.resolveInput(
      '192.168.1.99',
      localIpv4Addrs: const [],
    );
    expect(bareIp?.targetAddrs, ['192.168.1.99:53330']);

    final qr = PairingCode.resolveInput(
      'ss1://j?v=1&ip=192.168.1.99&p=53330',
      localIpv4Addrs: const [],
    );
    expect(qr?.qrUri, 'ss1://j?v=1&ip=192.168.1.99&p=53330');
  });
}
