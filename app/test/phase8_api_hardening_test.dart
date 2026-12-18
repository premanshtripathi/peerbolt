// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/pb_ffi_bindings.dart';
import 'package:peerbolt/core/anonymous_stats.dart';
import 'package:peerbolt/core/brand_config.dart';
import 'package:peerbolt/core/safe_http.dart';
import 'package:peerbolt/core/update_checker.dart';

void main() {
  group('Phase 8 Step B1 — Version Sync Guard', () {
    test('BrandConfig.appVersion matches app/pubspec.yaml and core/Cargo.toml', () {
      final pubspecText = File('pubspec.yaml').readAsStringSync();
      final pubspecMatch =
          RegExp(r'^version:\s*([^+\s]+)', multiLine: true).firstMatch(pubspecText);
      expect(pubspecMatch, isNotNull, reason: 'pubspec.yaml must declare version');
      final pubspecVer = pubspecMatch!.group(1)!.trim();

      final cargoText = File('../core/Cargo.toml').readAsStringSync();
      final cargoMatch =
          RegExp(r'^version\s*=\s*"([^"]+)"', multiLine: true).firstMatch(cargoText);
      expect(cargoMatch, isNotNull, reason: 'core/Cargo.toml must declare workspace version');
      final cargoVer = cargoMatch!.group(1)!.trim();

      expect(BrandConfig.appVersion, pubspecVer);
      expect(BrandConfig.appVersion, cargoVer);
    });
  });

  group('Phase 8 Step B1 — SafeHttp SSRF & Redirect Hardening', () {
    test('isPublicHttpsUri rejects non-HTTPS, credentials, private/loopback IPs, and local hosts', () {
      final rejected = [
        'http://peerbolt.premansh.in/updates.json',
        'javascript:alert(1)',
        'file:///etc/passwd',
        'https://user:pass@peerbolt.premansh.in/updates.json',
        'https://localhost/updates.json',
        'https://foo.localhost/updates.json',
        'https://printer.local/updates.json',
        'https://api.internal/updates.json',
        'https://intranet/updates.json',
        'https://127.0.0.1/updates.json',
        'https://10.0.0.1/updates.json',
        'https://172.16.5.1/updates.json',
        'https://192.168.1.10/updates.json',
        'https://169.254.169.254/latest/meta-data',
        'https://100.64.0.1/updates.json',
        'https://[::1]/updates.json',
        'https://[fc00::1]/updates.json',
        'https://[fe80::1]/updates.json',
        'https://[::ffff:127.0.0.1]/updates.json',
      ];
      for (final raw in rejected) {
        expect(
          SafeHttp.isPublicHttpsUri(Uri.tryParse(raw)),
          isFalse,
          reason: 'Must reject $raw',
        );
      }

      final accepted = [
        'https://peerbolt.premansh.in/updates.json',
        'https://peerbolt.org/downloads',
        'https://peerbolt.github.io/updates.json',
        'https://github.com/peerbolt/peerbolt/releases/latest',
        'https://1.1.1.1/updates.json',
      ];
      for (final raw in accepted) {
        expect(
          SafeHttp.isPublicHttpsUri(Uri.tryParse(raw)),
          isTrue,
          reason: 'Must accept $raw',
        );
      }
    });

    test('getText follows bounded 301/308 redirects, honors ETag 304, and caps hops', () async {
      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));
      final base = 'http://127.0.0.1:${server.port}';

      server.listen((req) async {
        switch (req.uri.path) {
          case '/hop1':
            req.response.statusCode = HttpStatus.movedPermanently;
            req.response.headers.set(HttpHeaders.locationHeader, '/hop2');
            await req.response.close();
            break;
          case '/hop2':
            req.response.statusCode = HttpStatus.permanentRedirect;
            req.response.headers.set(HttpHeaders.locationHeader, '/final');
            await req.response.close();
            break;
          case '/hop3':
            req.response.statusCode = HttpStatus.movedPermanently;
            req.response.headers.set(HttpHeaders.locationHeader, '/hop1');
            await req.response.close();
            break;
          case '/final':
            if (req.headers.value(HttpHeaders.ifNoneMatchHeader) == '"v1-etag"') {
              req.response.statusCode = HttpStatus.notModified;
              req.response.headers.set(HttpHeaders.etagHeader, '"v1-etag"');
              await req.response.close();
            } else {
              req.response.statusCode = HttpStatus.ok;
              req.response.headers.set(HttpHeaders.etagHeader, '"v1-etag"');
              req.response.write('{"ok":true}');
              await req.response.close();
            }
            break;
          default:
            req.response.statusCode = HttpStatus.notFound;
            await req.response.close();
        }
      });

      // 2 hops succeeds
      final ok = await SafeHttp.getText(
        Uri.parse('$base/hop1'),
        allowLoopbackForTest: true,
      );
      expect(ok, isNotNull);
      expect(ok!.statusCode, HttpStatus.ok);
      expect(ok.body, '{"ok":true}');
      expect(ok.etag, '"v1-etag"');

      // 304 Not Modified via ETag
      final cached = await SafeHttp.getText(
        Uri.parse('$base/final'),
        ifNoneMatch: '"v1-etag"',
        allowLoopbackForTest: true,
      );
      expect(cached, isNotNull);
      expect(cached!.statusCode, HttpStatus.notModified);
      expect(cached.body, isNull);

      // 3 hops exceeds default maxRedirects (2) -> rejected
      final tooMany = await SafeHttp.getText(
        Uri.parse('$base/hop3'),
        allowLoopbackForTest: true,
      );
      expect(tooMany, isNull);
    });

    test('postJson follows 308 permanent redirect and refuses 301 on POST', () async {
      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));
      final base = 'http://127.0.0.1:${server.port}';
      String? receivedBody;

      server.listen((req) async {
        if (req.uri.path == '/post-308') {
          await req.drain<void>();
          req.response.statusCode = HttpStatus.permanentRedirect;
          req.response.headers.set(HttpHeaders.locationHeader, '/ingest');
          await req.response.close();
        } else if (req.uri.path == '/post-301') {
          await req.drain<void>();
          req.response.statusCode = HttpStatus.movedPermanently;
          req.response.headers.set(HttpHeaders.locationHeader, '/ingest');
          await req.response.close();
        } else if (req.uri.path == '/ingest') {
          receivedBody = await utf8.decoder.bind(req).join();
          req.response.statusCode = HttpStatus.noContent;
          await req.response.close();
        }
      });

      final payload = {'app_ver': '0.0.1-dev', 'os': 'linux'};
      expect(
        await SafeHttp.postJson(
          Uri.parse('$base/post-301'),
          payload,
          allowLoopbackForTest: true,
        ),
        isFalse,
      );
      expect(receivedBody, isNull);

      expect(
        await SafeHttp.postJson(
          Uri.parse('$base/post-308'),
          payload,
          allowLoopbackForTest: true,
        ),
        isTrue,
      );
      expect(receivedBody, isNotNull);
      expect(jsonDecode(receivedBody!), payload);
    });
  });

  group('Phase 8 Step B1 — Signed Manifest, Cooldown, Fallback & Play Channel', () {
    test('verifies real Ed25519 signed manifest via pb-ffi and enables future domain migration', () async {
      // Generate an ephemeral keypair + signed manifest via compiled pb-cli binary
      final cli = File(
        Platform.isWindows
            ? '../core/target/release/peerbolt.exe'
            : '../core/target/release/peerbolt',
      );
      expect(cli.existsSync(), isTrue, reason: 'Release peerbolt CLI must be built');

      final keygenRes = await Process.run(cli.path, ['manifest', 'keygen']);
      expect(keygenRes.exitCode, 0, reason: '${keygenRes.stderr}');
      final outLines = (keygenRes.stdout as String).trim().split(RegExp(r'\r?\n'));
      final seedHex = outLines.firstWhere((l) => l.startsWith('PRIVATE_SEED_HEX=')).split('=')[1].trim();
      final pubkeyHex = outLines.firstWhere((l) => l.startsWith('PUBLIC_KEY_HEX=')).split('=')[1].trim();

      final tmp = await Directory.systemTemp.createTemp('pb_manifest_sig_test_');
      addTearDown(() => tmp.delete(recursive: true));

      final seedFile = File('${tmp.path}/seed.hex')..writeAsStringSync(seedHex);
      final rawPayloadFile = File('${tmp.path}/raw.json')
        ..writeAsStringSync(jsonEncode({
          'latest_version': '2.0.0',
          'urgency': 'recommended',
          'message': 'PeerBolt moved to peerbolt.org and github.com/peerbolt!',
          'canonical_site_url': 'https://peerbolt.org',
          'issue_tracker_url': 'https://github.com/peerbolt/peerbolt/issues/new',
          'stats_endpoint_url': 'https://peerbolt.org/api/v1/stats',
          'downloads': {
            'linux': 'https://peerbolt.org/downloads/linux',
            'android_play': 'https://play.google.com/store/apps/details?id=in.premansh.peerbolt',
            'default': 'https://peerbolt.org/downloads',
          },
        }));
      final signedFile = File('${tmp.path}/updates.json');

      final signRes = await Process.run(cli.path, [
        'manifest',
        'sign',
        '--seed-file',
        seedFile.path,
        '--input',
        rawPayloadFile.path,
        '--output',
        signedFile.path,
      ]);
      expect(signRes.exitCode, 0, reason: '${signRes.stderr}');
      final signedRaw = signedFile.readAsStringSync();

      final bindings = PbFfiBindings();
      bool ffiVerify(String pk, String payload, String sig) =>
          bindings.verifyManifestEd25519(pubkeyHex: pk, payloadUtf8: payload, sigB64: sig);

      // 1. Valid signed manifest passes and unlocks new domain/org URLs
      final client = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '1.0.0',
        publicKeyHex: pubkeyHex,
        signatureVerifier: ffiVerify,
        fetcher: (_) async => signedRaw,
      );
      final ok = await client.check(enabled: true);
      expect(ok.status, UpdateCheckStatus.updateAvailable);
      expect(ok.signatureVerified, isTrue);
      expect(ok.manifest!.canonicalSiteUrl, 'https://peerbolt.org');
      expect(ok.manifest!.issueTrackerUrl, 'https://github.com/peerbolt/peerbolt/issues/new');
      expect(ok.manifest!.statsEndpointUrl, 'https://peerbolt.org/api/v1/stats');
      expect(ok.resolveDownloadUrl(osKey: 'linux'), 'https://peerbolt.org/downloads/linux');

      // 2. Tampered signed manifest is hard-rejected
      final tamperedEnv = jsonDecode(signedRaw) as Map<String, dynamic>;
      tamperedEnv['payload_json'] = (tamperedEnv['payload_json'] as String)
          .replaceFirst('peerbolt.org', 'evil.example');
      final tamperedClient = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '1.0.0',
        publicKeyHex: pubkeyHex,
        signatureVerifier: ffiVerify,
        fetcher: (_) async => jsonEncode(tamperedEnv),
      );
      final bad = await tamperedClient.check(enabled: true);
      expect(bad.status, UpdateCheckStatus.offlineOrError);
      expect(bad.hasUpdate, isFalse);

      // 3. Unsigned manifest is hard-rejected when publicKeyHex is configured
      final unsignedClient = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '1.0.0',
        publicKeyHex: pubkeyHex,
        signatureVerifier: ffiVerify,
        fetcher: (_) async => rawPayloadFile.readAsStringSync(),
      );
      final rejectedUnsigned = await unsignedClient.check(enabled: true);
      expect(rejectedUnsigned.status, UpdateCheckStatus.offlineOrError);
      expect(rejectedUnsigned.hasUpdate, isFalse);
    });

    test('unsigned dev manifest cannot override canonical URLs or link to unallowlisted hosts', () async {
      final client = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '0.0.1-dev',
        publicKeyHex: '',
        fetcher: (_) async => jsonEncode({
          'latest_version': '1.0.0',
          'urgency': 'info',
          'message': 'Dev check',
          'canonical_site_url': 'https://evil.example',
          'issue_tracker_url': 'https://evil.example/issues',
          'stats_endpoint_url': 'https://evil.example/stats',
          'downloads': {
            'linux': 'https://evil.example/malware.tar.gz',
            'default': 'https://peerbolt.premansh.in/downloads',
          },
        }),
      );
      final res = await client.check(enabled: true);
      expect(res.status, UpdateCheckStatus.updateAvailable);
      expect(res.signatureVerified, isFalse);
      expect(res.manifest!.canonicalSiteUrl, isNull);
      expect(res.manifest!.issueTrackerUrl, isNull);
      expect(res.manifest!.statsEndpointUrl, isNull);
      expect(res.resolveDownloadUrl(osKey: 'linux'), 'https://peerbolt.premansh.in/downloads');
    });

    test('enforces 12-hour background cooldown, bypasses for manual check, and falls back to peerbolt.github.io', () async {
      final requestedUris = <String>[];
      final now = DateTime.utc(2026, 12, 12, 18, 0, 0);

      final client = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        fallbackManifestUrl: 'https://peerbolt.github.io/updates.json',
        currentVersion: '1.0.0',
        httpFetcher: (uri, etag) async {
          requestedUris.add(uri.toString());
          if (uri.host == 'peerbolt.premansh.in') {
            return SafeHttpResponse(statusCode: HttpStatus.notFound, finalUri: uri);
          }
          return SafeHttpResponse(
            statusCode: HttpStatus.ok,
            finalUri: uri,
            etag: '"gh-etag-1"',
            body: jsonEncode({
              'latest_version': '1.1.0',
              'urgency': 'info',
              'message': 'Served from GitHub org fallback mirror',
            }),
          );
        },
      );

      // Within 12h cooldown -> zero network calls
      final skipped = await client.check(
        enabled: true,
        isManual: false,
        lastCheckedAt: now.subtract(const Duration(hours: 6)),
        now: now,
      );
      expect(skipped.skippedByCooldown, isTrue);
      expect(requestedUris, isEmpty);

      // Manual check bypasses cooldown and falls back cleanly from primary 404 to peerbolt.github.io
      final manual = await client.check(
        enabled: true,
        isManual: true,
        lastCheckedAt: now.subtract(const Duration(hours: 6)),
        now: now,
      );
      expect(manual.hasUpdate, isTrue);
      expect(manual.sourceUrl, 'https://peerbolt.github.io/updates.json');
      expect(requestedUris, [
        'https://peerbolt.premansh.in/updates.json',
        'https://peerbolt.github.io/updates.json',
      ]);
    });

    test('android_play channel strictly resolves to Google Play Store URL', () async {
      final client = UpdateCheckerClient(
        compiledOut: false,
        manifestUrl: 'https://peerbolt.premansh.in/updates.json',
        currentVersion: '1.0.0',
        distributionChannel: 'play',
        fetcher: (_) async => jsonEncode({
          'latest_version': '1.2.0',
          'urgency': 'info',
          'message': 'Play update',
          'downloads': {
            'android': 'https://github.com/premanshtripathi/peerbolt/releases/latest',
            'android_play': 'https://github.com/premanshtripathi/peerbolt/releases/latest', // non-Play host rejected
            'default': 'https://peerbolt.premansh.in/downloads',
          },
        }),
      );
      final res = await client.check(enabled: true);
      expect(res.hasUpdate, isTrue);
      expect(res.resolveDownloadUrl(osKey: 'android_play'), BrandConfig.playStoreUrl);
    });

    test('AnonymousStatsClient rejects private IPs and enforces strict 7-field value sanitization', () async {
      var calls = 0;
      final client = AnonymousStatsClient(
        compiledOut: false,
        endpointUrl: 'https://192.168.1.5/api/v1/stats',
        poster: (_, __) async {
          calls++;
          return true;
        },
      );
      const evt = AnonymousStatsEvent(
        appVer: '0.0.1-dev',
        os: 'linux',
        event: 'bogus_event_injection',
        errorCode: 'ERR /home/alice/file.txt',
        transport: 'bogus_transport',
        sizeBucket: '999PB',
        speedBucket: '999GBps',
      );
      expect(await client.sendIfAllowed(userOptedIn: true, event: evt), isFalse);
      expect(calls, 0);

      final sanitized = evt.toJson();
      expect(sanitized.keys.toSet(), AnonymousStatsEvent.allowedKeys);
      expect(sanitized['event'], 'transfer_failed');
      expect(sanitized['transport'], 'unknown');
      expect(sanitized['size_bucket'], '0');
      expect(sanitized['speed_bucket'], 'n/a');
      expect(sanitized['error_code']!.contains('/'), isFalse);
    });
  });
}
