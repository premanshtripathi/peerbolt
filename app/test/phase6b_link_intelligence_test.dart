// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/link_intelligence.dart';
import 'package:peerbolt/core/speed_timeline.dart';
import 'package:peerbolt/features/transfers/transfer_history_model.dart';

void main() {
  group('#41d-1 C1/C2/C5/F6 Live Link Intelligence & Label Split', () {
    test('formatLinkClassLabel distinguishes 10 GbE from 2.5G+ Ethernet and Thunderbolt/USB4', () {
      const eth10g = FfiPathStat(
        class_: FfiLinkClass.wiredEthernet2_5GPlus,
        speedBps: 10000000000,
        rttMs: 1,
        connections: 4,
      );
      const eth25g = FfiPathStat(
        class_: FfiLinkClass.wiredEthernet2_5GPlus,
        speedBps: 2500000000,
        rttMs: 1,
        connections: 2,
      );
      const tb = FfiPathStat(
        class_: FfiLinkClass.thunderboltOrUsb4,
        speedBps: 20000000000,
        rttMs: 1,
        connections: 4,
      );

      expect(formatLinkClassLabel(eth10g), '10 GbE');
      expect(formatLinkClassLabel(eth25g), 'Ethernet 2.5G+');
      expect(formatLinkClassLabel(tb), 'Thunderbolt / USB4');
      expect(describePathTopology(tb), 'Direct Cable');
      expect(describePathTopology(eth10g), 'Wired LAN');
    });

    test('evaluateSmartLinkHint flags weak RSSI, 2.4 GHz, and congested router links', () {
      const wifi5gPath = [
        FfiPathStat(
          class_: FfiLinkClass.wifi5or6GHz,
          speedBps: 866000000,
          rttMs: 4,
          connections: 2,
        ),
      ];

      final weak = evaluateSmartLinkHint(
        paths: wifi5gPath,
        wifi: const WifiLinkTelemetry(
          rssiDbm: -78,
          frequencyMhz: 5180,
          band: '5 GHz',
          linkSpeedMbps: 433,
          wifiStandard: 'Wi-Fi 5',
        ),
        currentSpeedMBps: 22.0,
      );
      expect(weak?.code, 'weak_rssi');

      final band24 = evaluateSmartLinkHint(
        paths: const [
          FfiPathStat(
            class_: FfiLinkClass.wifi2_4GHzOrFastEthernet,
            speedBps: 72000000,
            rttMs: 8,
            connections: 1,
          ),
        ],
        wifi: const WifiLinkTelemetry(
          rssiDbm: -55,
          frequencyMhz: 2437,
          band: '2.4 GHz',
          linkSpeedMbps: 72,
          wifiStandard: 'Wi-Fi 4',
        ),
        currentSpeedMBps: 5.5,
      );
      expect(band24?.code, 'band_2_4ghz');

      final routerSlow = evaluateSmartLinkHint(
        paths: wifi5gPath,
        wifi: const WifiLinkTelemetry(
          rssiDbm: -52,
          frequencyMhz: 5220,
          band: '5 GHz',
          linkSpeedMbps: 866,
          wifiStandard: 'Wi-Fi 6',
          isDirect: false,
        ),
        currentSpeedMBps: 10.0, // 80 Mbps < 18% of 866 Mbps
      );
      expect(routerSlow?.code, 'router_bottleneck');

      final healthy = evaluateSmartLinkHint(
        paths: wifi5gPath,
        wifi: const WifiLinkTelemetry(
          rssiDbm: -52,
          frequencyMhz: 5220,
          band: '5 GHz',
          linkSpeedMbps: 866,
          wifiStandard: 'Wi-Fi 6',
          isDirect: false,
        ),
        currentSpeedMBps: 65.0,
      );
      expect(healthy, isNull);
    });

    test('SpeedTimelineSample and TransferRecord persist optional radio telemetry without SSID/BSSID', () {
      final rec = TransferRecord(
        id: 'rec_c1',
        session: 21,
        direction: TransferDirection.sent,
        status: TransferStatus.completed,
        peerName: 'Android Phone',
        fileNames: const ['archive.tar'],
        fileCount: 1,
        bytesTransferred: 100000000,
        totalBytes: 100000000,
        durationMs: 2000,
        avgSpeedMBps: 50.0,
        peakSpeedMBps: 58.0,
        timestamp: DateTime.utc(2026, 12, 10),
        speedTimeline: const [
          SpeedTimelineSample(
            sec: 0,
            mbps: 42.0,
            streams: 2,
            rssiDbm: -58,
            linkSpeedMbps: 866,
          ),
          SpeedTimelineSample(
            sec: 1,
            mbps: 58.0,
            streams: 3,
            rssiDbm: -57,
            linkSpeedMbps: 866,
          ),
        ],
        wifiTelemetry: const WifiLinkTelemetry(
          rssiDbm: -57,
          frequencyMhz: 5180,
          band: '5 GHz',
          linkSpeedMbps: 866,
          wifiStandard: 'Wi-Fi 6',
          interfaceName: 'wlan0',
          isDirect: false,
        ).toJson(),
      );

      final rt = TransferRecord.fromJson(rec.toJson());
      expect(rt.speedTimeline.length, 2);
      expect(rt.speedTimeline.first.rssiDbm, -58);
      expect(rt.speedTimeline.first.linkSpeedMbps, 866);
      expect(rt.wifiTelemetry?['wifiStandard'], 'Wi-Fi 6');
      expect(rt.wifiTelemetry?.containsKey('ssid'), isFalse);
      expect(rt.wifiTelemetry?.containsKey('bssid'), isFalse);

      final anon = rec.toAnonymizedJson();
      expect(anon['wifiTelemetry']?['band'], '5 GHz');
    });
  });
}
