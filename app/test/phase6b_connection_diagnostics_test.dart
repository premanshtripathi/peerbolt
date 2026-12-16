// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/connection_diagnostics.dart';

void main() {
  group('#41d-2 C3 Probe-Based Diagnose Connection & C7 WIFI: QR', () {
    test('isInAnyLocalIpv4Subnet handles /24 and wider campus /21 subnets accurately', () {
      expect(isInAnyLocalIpv4Subnet(const ['192.168.1.42/24'], '192.168.1.99'), isTrue);
      expect(isInAnyLocalIpv4Subnet(const ['192.168.1.42/24'], '192.168.2.10'), isFalse);
      expect(isInAnyLocalIpv4Subnet(const ['10.21.140.5/21'], '10.21.143.200'), isTrue);
      expect(isInAnyLocalIpv4Subnet(const ['10.21.140.5/21'], '10.21.145.10'), isFalse);
    });

    test('diagnosePeerConnection classifies multicastBlocked, firewall, AP isolation, and subnet mismatch', () {
      const probeOk = FfiPeerProbeResult(
        resolvedAddr: '192.168.1.50:41330',
        rttMs: 3,
        peerIdHex: '00112233445566778899aabbccddeeff',
        displayName: 'Laptop',
        deviceClass: 'desktop',
        appVersion: '0.0.1-dev',
        trustLevel: FfiTrustLevel.unknown,
        visibilityRestricted: false,
      );

      final multicast = diagnosePeerConnection(
        localCidrs: const ['192.168.1.42/24'],
        targetEndpoint: '192.168.1.50:41330',
        discoveredViaLan: false,
        probeResult: probeOk,
      );
      expect(multicast.code, ConnectionDiagnosisCode.multicastBlocked);
      expect(multicast.isHealthy, isTrue);

      final firewall = diagnosePeerConnection(
        localCidrs: const ['192.168.1.42/24'],
        targetEndpoint: '192.168.1.50:41330',
        discoveredViaLan: true,
        probeError: 'Connection refused (os error 111)',
      );
      expect(firewall.code, ConnectionDiagnosisCode.firewallBlocked);

      final isolation = diagnosePeerConnection(
        localCidrs: const ['10.21.140.5/21'],
        targetEndpoint: '10.21.141.80:41330',
        discoveredViaLan: false,
        probeError: 'Connection timed out',
      );
      expect(isolation.code, ConnectionDiagnosisCode.apClientIsolation);

      final mismatch = diagnosePeerConnection(
        localCidrs: const ['192.168.1.42/24'],
        targetEndpoint: '192.168.43.1:41330',
        discoveredViaLan: false,
        probeError: 'Connection timed out',
      );
      expect(mismatch.code, ConnectionDiagnosisCode.subnetMismatch);
    });

    test('formatStandardWifiQr escapes special characters per ZXing WIFI: spec', () {
      final qr = formatStandardWifiQr(
        ssid: 'AndroidShare;Lab:1',
        passphrase: r'pass,word"1\2',
        security: 'wpa2',
      );
      expect(qr, r'WIFI:T:WPA;S:AndroidShare\;Lab\:1;P:pass\,word\"1\\2;;');

      final openQr = formatStandardWifiQr(
        ssid: 'OpenDirect',
        passphrase: '',
        security: 'open',
      );
      expect(openQr, 'WIFI:T:nopass;S:OpenDirect;;');
    });
  });
}
