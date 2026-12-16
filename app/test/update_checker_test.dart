// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/brand_config.dart';
import 'package:peerbolt/core/persisted_formats.dart';
import 'package:peerbolt/core/update_checker.dart';

void main() {
  group('SemVer parsing & precedence (#43b)', () {
    test('orders dev, alpha, beta, rc, stable, patch, minor, major correctly', () {
      final ordered = [
        '0.0.1-dev',
        '0.0.1',
        '1.0.0-alpha.1',
        '1.0.0-beta.2',
        '1.0.0-beta.11',
        '1.0.0-rc.1',
        '1.0.0',
        '1.0.1+build.42',
        '1.2.0',
        '2.0.0',
      ].map((s) => SemVer.tryParse(s)!).toList();

      for (var i = 0; i < ordered.length - 1; i++) {
        expect(
          ordered[i].compareTo(ordered[i + 1]) < 0,
          isTrue,
          reason: '${ordered[i]} must sort before ${ordered[i + 1]}',
        );
      }
      expect(SemVer.tryParse('v1.0.0')!.compareTo(SemVer.tryParse('1.0.0')!), 0);
      expect(SemVer.tryParse('not-a-version'), isNull);
    });
  });

  group('UpdateCheckerClient (#43b)', () {
    test('parses dynamic updates.json, promotes urgency below min_recommended, and sanitizes URLs', () async {
      var calls = 0;
      Uri? capturedUri;
      final manifestJson = jsonEncode({
        'latest_version': '1.2.0',
        'min_recommended_version': '1.0.0',
        'urgency': 'info',
        'message': 'Faster Wi-Fi 6 transfers and protocol v1.2 polish.',
        'changelog': [
          'Zero-copy streaming fixes',
          'Bluetooth low-power discovery option',
        ],
        'downloads': {
          'linux': 'https://peerbolt.premansh.in/downloads/linux',
          'android': 'http://insecure.example.com/apk', // must be rejected
          'windows': 'javascript:alert(1)', // must be rejected
          'default': 'https://peerbolt.premansh.in/downloads',
        },
      });

      final client = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '0.9.5',
        fetcher: (uri) async {
          calls++;
          capturedUri = uri;
          return manifestJson;
        },
      );

      final result = await client.check(enabled: true);
      expect(calls, 1);
      expect(capturedUri?.query, isEmpty, reason: 'Zero query params / device IDs allowed');
      expect(result.status, UpdateCheckStatus.updateAvailable);
      expect(result.hasUpdate, isTrue);
      expect(result.belowMinRecommended, isTrue);
      expect(result.effectiveUrgency, UpdateUrgency.recommended);
      expect(result.manifest!.message, contains('Wi-Fi 6'));
      expect(result.manifest!.changelog.length, 2);
      expect(
        result.resolveDownloadUrl(osKey: 'linux'),
        'https://peerbolt.premansh.in/downloads/linux',
      );
      // Rejected non-HTTPS links must fall back to safe default HTTPS URL
      expect(
        result.resolveDownloadUrl(osKey: 'android'),
        'https://peerbolt.premansh.in/downloads',
      );
      expect(
        result.resolveDownloadUrl(osKey: 'windows'),
        'https://peerbolt.premansh.in/downloads',
      );
    });

    test('returns upToDate when installed version matches or exceeds latest_version', () async {
      final client = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '1.2.0',
        fetcher: (_) async => jsonEncode({
          'latest_version': '1.2.0',
          'urgency': 'security',
          'message': 'Security fix',
        }),
      );

      final result = await client.check(enabled: true);
      expect(result.status, UpdateCheckStatus.upToDate);
      expect(result.hasUpdate, isFalse);
    });

    test('enforces DISABLE_UPDATE_CHECK compile-time kill switch for both auto and manual checks', () async {
      var calls = 0;
      final client = UpdateCheckerClient(
        compiledOut: true,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '0.0.1-dev',
        fetcher: (_) async {
          calls++;
          return '{}';
        },
      );

      final autoRes = await client.check(enabled: true, isManual: false);
      final manualRes = await client.check(enabled: true, isManual: true);
      expect(autoRes.status, UpdateCheckStatus.compiledOut);
      expect(manualRes.status, UpdateCheckStatus.compiledOut);
      expect(calls, 0);
    });

    test('skips background check when user disables toggle, but permits manual check', () async {
      var calls = 0;
      final client = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '0.0.1-dev',
        fetcher: (_) async {
          calls++;
          return jsonEncode({
            'latest_version': '1.0.0',
            'urgency': 'security',
            'message': 'Critical update',
          });
        },
      );

      final bgRes = await client.check(enabled: false, isManual: false);
      expect(bgRes.status, UpdateCheckStatus.disabled);
      expect(calls, 0);

      final manualRes = await client.check(enabled: false, isManual: true);
      expect(manualRes.status, UpdateCheckStatus.updateAvailable);
      expect(manualRes.effectiveUrgency, UpdateUrgency.security);
      expect(calls, 1);
    });

    test('fails silently offline or on malformed manifest without throwing', () async {
      final offlineClient = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '1.0.0',
        fetcher: (_) async => throw const SocketException('Network unreachable'),
      );
      final offlineRes = await offlineClient.check(enabled: true);
      expect(offlineRes.status, UpdateCheckStatus.offlineOrError);
      expect(offlineRes.hasUpdate, isFalse);

      final badJsonClient = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '1.0.0',
        fetcher: (_) async => 'not-json',
      );
      final badRes = await badJsonClient.check(enabled: true);
      expect(badRes.status, UpdateCheckStatus.offlineOrError);
      expect(badRes.resolveDownloadUrl(), BrandConfig.downloadsUrl);
    });

    test('settings.json persists autoUpdateCheckEnabled cleanly in v1 schema', () {
      final encoded = PersistedFormats.encodeSettingsJson({
        'deviceName': 'Test PC',
        'autoUpdateCheckEnabled': false,
      });
      final decoded = PersistedFormats.decodeSettingsJson(encoded);
      expect(decoded.detectedVersion, kSettingsSchemaVersion);
      expect(decoded.data['autoUpdateCheckEnabled'], isFalse);
    });
  });
}
