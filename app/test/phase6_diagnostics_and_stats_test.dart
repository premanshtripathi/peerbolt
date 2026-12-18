// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/l10n/generated/app_localizations_hi.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/anonymous_stats.dart';
import 'package:peerbolt/core/brand_config.dart';
import 'package:peerbolt/core/diagnostics_export.dart';
import 'package:peerbolt/core/engine_controller.dart';
import 'package:peerbolt/features/transfers/transfer_history_model.dart';

void main() {
  group('#37 & #38 DiagnosticsExporter sanitization and export', () {
    test('strips Unix/Windows usernames and IPv4 addresses by default', () {
      const raw =
          'Read failed /home/alice/secret.pdf and C:\\Users\\bob\\Downloads\\tax.pdf from 192.168.1.55:41330 (v0.0.1-dev)';
      final clean = DiagnosticsExporter.sanitizeText(raw);
      expect(clean.contains('alice'), isFalse);
      expect(clean.contains('bob'), isFalse);
      expect(clean.contains('192.168.1.55'), isFalse);
      expect(clean.contains('/home/<redacted>/secret.pdf'), isTrue);
      expect(clean.contains(r'C:\Users\<redacted>\Downloads\tax.pdf'), isTrue);
      expect(clean.contains('<ip>:41330'), isTrue);
      expect(clean.contains('v0.0.1-dev'), isTrue);

      expect(DiagnosticsExporter.sanitizeText(raw, unredacted: true), raw);
    });

    test('buildReport omits raw IPs, caps wire errors at 200, and saves valid JSON', () async {
      final ifaces = [
        const FfiInterfaceInfo(
          name: 'wlan0',
          friendlyName: 'Wi-Fi',
          ipAddresses: ['192.168.1.15', 'fe80::1'],
          ipv4Cidrs: ['192.168.1.15/24'],
          linkClass: FfiLinkClass.wifi5or6GHz,
          speedBps: 866000000,
          isExcluded: false,
        ),
      ];
      final history = List.generate(
        250,
        (i) => TransferRecord(
          id: 'rec_$i',
          session: i + 1,
          direction: TransferDirection.received,
          status: TransferStatus.failed,
          peerName: 'SecretDeviceName',
          fileNames: const ['private_doc.pdf'],
          fileCount: 1,
          bytesTransferred: 0,
          totalBytes: 1024,
          durationMs: 100,
          avgSpeedMBps: 0,
          peakSpeedMBps: 0,
          timestamp: DateTime.utc(2026, 12, 8),
          errorCode: 'WIRE_ERR',
          wireErrorCode: 0x09,
          errorDetail: 'Failed at /home/alice/private_doc.pdf from 10.0.0.4',
        ),
      );

      final report = DiagnosticsExporter.buildReport(
        appVersion: BrandConfig.appVersion,
        osName: 'linux',
        osVersion: 'Ubuntu 26.04',
        telemetryCompiledOut: false,
        anonymousStatsEnabled: false,
        hardwareKeyWrapActive: true,
        hasWrappedIdentityKeyFile: true,
        hasPlaintextIdentityKeyFile: false,
        defaultCollisionPolicy: 'AutoRename',
        cryptoBackend: const {
          'resolver': 'RingResolver+DefaultFallback',
          'hardware_aes_gcm': 'true',
          'preferred_cipher': 'AES-256-GCM',
        },
        localPort: 41330,
        visibility: 'Contacts',
        linkPreference: 'all',
        interfaces: ifaces,
        firewallStatus: 'linux:UFW',
        unredactedLogging: false,
        logFileExists: true,
        logSizeBytes: 4096,
        engineDiagnostics: const [],
        history: history,
      );

      final encoded = jsonEncode(report);
      expect(encoded.contains('192.168.1.15'), isFalse);
      expect(encoded.contains('10.0.0.4'), isFalse);
      expect(encoded.contains('alice'), isFalse);
      expect(encoded.contains('SecretDeviceName'), isFalse);
      expect((report['recent_wire_errors'] as List).length, 200);
      expect((report['network'] as Map)['firewall_status'], 'linux:UFW');

      final tmp = await Directory.systemTemp.createTemp('pb_diag_export_test_');
      try {
        final saved = await DiagnosticsExporter.saveReportToDirectory(
          report: report,
          destDir: tmp.path,
          now: DateTime.utc(2026, 12, 8, 12, 30, 0),
        );
        expect(saved.endsWith('peerbolt-diagnostics-20261208_123000.json'), isTrue);
        final decoded = jsonDecode(await File(saved).readAsString()) as Map<String, dynamic>;
        expect(decoded['schema_version'], 1);
      } finally {
        await tmp.delete(recursive: true);
      }
    });
  });

  group('#39 & #40 AnonymousStatsClient kill-switch, opt-in & strict zero-PII schema', () {
    const sampleEvent = AnonymousStatsEvent(
      appVer: '0.0.1-dev',
      os: 'linux',
      event: 'transfer_completed',
      errorCode: 'none',
      transport: 'wifi_5_6ghz',
      sizeBucket: '100MB-1GB',
      speedBucket: '25-75MBps',
    );

    test('schema contains strictly the 7 allowed coarse keys', () {
      final json = sampleEvent.toJson();
      expect(json.keys.toSet(), AnonymousStatsEvent.allowedKeys);
      expect(AnonymousStatsEvent.bucketSizeBytes(512 * 1024), '<1MB');
      expect(AnonymousStatsEvent.bucketSizeBytes(50 * 1024 * 1024), '10MB-100MB');
      expect(AnonymousStatsEvent.bucketSpeedMBps(62.5), '25-75MBps');
      expect(AnonymousStatsEvent.normalizeTransport('Hotspot / Wi-Fi P2P'), 'hotspot_p2p');
    });

    test('is a silent no-op when disabled, compiled out, or unconfigured', () async {
      var calls = 0;
      Future<bool> fakePost(Uri _, Map<String, String> __) async {
        calls++;
        return true;
      }

      // 1. Default OFF (userOptedIn: false)
      final c1 = AnonymousStatsClient(
        compiledOut: false,
        endpointUrl: 'https://stats.premansh.in/v1/event',
        poster: fakePost,
      );
      expect(await c1.sendIfAllowed(userOptedIn: false, event: sampleEvent), isFalse);

      // 2. Compiled out (DISABLE_TELEMETRY=true)
      final c2 = AnonymousStatsClient(
        compiledOut: true,
        endpointUrl: 'https://stats.premansh.in/v1/event',
        poster: fakePost,
      );
      expect(await c2.sendIfAllowed(userOptedIn: true, event: sampleEvent), isFalse);

      // 3. Unconfigured endpoint (Phase 6 default until Phase 8 #49)
      final c3 = AnonymousStatsClient(
        compiledOut: false,
        endpointUrl: '',
        poster: fakePost,
      );
      expect(await c3.sendIfAllowed(userOptedIn: true, event: sampleEvent), isFalse);

      // 4. Non-HTTPS endpoint rejected
      final c4 = AnonymousStatsClient(
        compiledOut: false,
        endpointUrl: 'http://insecure.example.com/event',
        poster: fakePost,
      );
      expect(await c4.sendIfAllowed(userOptedIn: true, event: sampleEvent), isFalse);
      expect(calls, 0);

      // 5. Explicitly opted in + compiled in + HTTPS endpoint -> posts strictly 7 keys
      Map<String, String>? captured;
      final c5 = AnonymousStatsClient(
        compiledOut: false,
        endpointUrl: 'https://stats.premansh.in/v1/event',
        poster: (uri, body) async {
          captured = body;
          calls++;
          return true;
        },
      );
      expect(await c5.sendIfAllowed(userOptedIn: true, event: sampleEvent), isTrue);
      expect(calls, 1);
      expect(captured?.keys.toSet(), AnonymousStatsEvent.allowedKeys);
    });
  });

  test('mapWireErrorToUserRemedy handles E_VERSION (0x02) and unknown future wire codes (N6/N7)', () {
    final ver = mapWireErrorToUserRemedy(const FfiCoreError(
      code: 'Version',
      wireCode: 0x02,
      retryable: false,
      messageKey: 'error.wire.version',
      detail: 'no common version',
    ));
    expect(ver.title, 'Update Required');
    expect(ver.shortExplanation, contains('incompatible protocol version'));

    final future = mapWireErrorToUserRemedy(const FfiCoreError(
      code: 'Unknown(0x42)',
      wireCode: 0x42,
      retryable: false,
      messageKey: 'error.wire.unknown',
      detail: 'future error',
    ));
    expect(future.title, 'Unsupported Error (0x42)');
    expect(future.shortExplanation, contains('0x42'));
  });

  test('mapWireErrorToUserRemedy maps TrustedOnly, unreachable, and Hindi remedies cleanly', () {
    const trustedErr = FfiCoreError(
      code: 'Auth',
      wireCode: 0x03,
      retryable: false,
      messageKey: 'error.wire.auth',
      detail: 'Device visibility is Trusted Only; untrusted peer rejected',
    );
    expect(isLocalPrivacyRejectionError(trustedErr), isTrue);
    final enTrusted = mapWireErrorToUserRemedy(trustedErr);
    expect(enTrusted.title, 'Blocked by Trusted Only');
    expect(enTrusted.shortExplanation, contains('Everyone'));

    final hiTrusted = mapWireErrorToUserRemedy(trustedErr, l10n: AppLocalizationsHi());
    expect(hiTrusted.title, contains('विश्वस्त'));

    const refusedErr = FfiCoreError(
      code: 'CONNECTION_ERROR',
      wireCode: 0x0C,
      retryable: true,
      messageKey: 'error.connection',
      detail: 'All 2 candidates failed: Connection refused (os error 111)',
    );
    expect(isLocalPrivacyRejectionError(refusedErr), isFalse);
    final formatted = formatUserFacingError(refusedErr);
    expect(formatted, contains("Couldn't Reach Device"));
    expect(formatted, isNot(contains('FfiCoreError')));
    expect(formatted, isNot(contains('Protocol Violation')));

    final sockFormatted = formatUserFacingError(const SocketException('Connection refused'));
    expect(sockFormatted, contains("Couldn't Reach Device"));
  });
}
