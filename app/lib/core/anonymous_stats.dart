// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'brand_config.dart';
import 'safe_http.dart';

/// Strict zero-PII coarse-bucket analytics event (#40).
///
/// Only the 7 allowlisted coarse fields below can ever be serialized:
/// `app_ver`, `os`, `event`, `error_code`, `transport`, `size_bucket`, `speed_bucket`.
/// Zero filenames, file paths, IP addresses, SSIDs, or device/peer identifiers.
class AnonymousStatsEvent {
  static const int maxFieldLength = 48;

  static const Set<String> allowedEvents = <String>{
    'transfer_completed',
    'transfer_failed',
    'transfer_cancelled',
  };

  static const Set<String> allowedTransports = <String>{
    'thunderbolt',
    'ethernet_2_5g_plus',
    'ethernet_1g',
    'usb_tether',
    'hotspot_p2p',
    'wifi_5_6ghz',
    'wifi_2_4ghz',
    'unknown',
  };

  static const Set<String> allowedSizeBuckets = <String>{
    '0',
    '<1MB',
    '1MB-10MB',
    '10MB-100MB',
    '100MB-1GB',
    '1GB-10GB',
    '>10GB',
  };

  static const Set<String> allowedSpeedBuckets = <String>{
    'n/a',
    '<5MBps',
    '5-25MBps',
    '25-75MBps',
    '75-150MBps',
    '>150MBps',
  };

  final String appVer;
  final String os;
  final String event;
  final String errorCode;
  final String transport;
  final String sizeBucket;
  final String speedBucket;

  const AnonymousStatsEvent({
    required this.appVer,
    required this.os,
    required this.event,
    required this.errorCode,
    required this.transport,
    required this.sizeBucket,
    required this.speedBucket,
  });

  static const Set<String> allowedKeys = <String>{
    'app_ver',
    'os',
    'event',
    'error_code',
    'transport',
    'size_bucket',
    'speed_bucket',
  };

  static String _clampToken(String raw, {required String fallback, int maxLen = maxFieldLength}) {
    final clean = raw.trim().replaceAll(RegExp(r'[^A-Za-z0-9_.<>+/:-]'), '');
    if (clean.isEmpty) return fallback;
    return clean.length > maxLen ? clean.substring(0, maxLen) : clean;
  }

  Map<String, String> toJson() => <String, String>{
        'app_ver': _clampToken(appVer, fallback: 'unknown', maxLen: 32),
        'os': _clampToken(os.toLowerCase(), fallback: 'unknown', maxLen: 24),
        'event': allowedEvents.contains(event) ? event : 'transfer_failed',
        'error_code': sanitizeErrorCode(errorCode, null),
        'transport': allowedTransports.contains(transport) ? transport : 'unknown',
        'size_bucket': allowedSizeBuckets.contains(sizeBucket) ? sizeBucket : '0',
        'speed_bucket': allowedSpeedBuckets.contains(speedBucket) ? speedBucket : 'n/a',
      };

  static String bucketSizeBytes(int bytes) {
    if (bytes <= 0) return '0';
    if (bytes < 1024 * 1024) return '<1MB';
    if (bytes < 10 * 1024 * 1024) return '1MB-10MB';
    if (bytes < 100 * 1024 * 1024) return '10MB-100MB';
    if (bytes < 1024 * 1024 * 1024) return '100MB-1GB';
    if (bytes < 10 * 1024 * 1024 * 1024) return '1GB-10GB';
    return '>10GB';
  }

  static String bucketSpeedMBps(double? speedMBps) {
    if (speedMBps == null || speedMBps <= 0) return 'n/a';
    if (speedMBps < 5.0) return '<5MBps';
    if (speedMBps < 25.0) return '5-25MBps';
    if (speedMBps < 75.0) return '25-75MBps';
    if (speedMBps < 150.0) return '75-150MBps';
    return '>150MBps';
  }

  static String normalizeTransport(String? medium) {
    final s = (medium ?? '').toLowerCase();
    if (s.contains('thunderbolt') || s.contains('usb4')) return 'thunderbolt';
    if (s.contains('2.5g') || s.contains('2_5g')) return 'ethernet_2_5g_plus';
    if (s.contains('ethernet') || s.contains('1g')) return 'ethernet_1g';
    if (s.contains('tether')) return 'usb_tether';
    if (s.contains('hotspot') || s.contains('p2p') || s.contains('direct')) {
      return 'hotspot_p2p';
    }
    if (s.contains('5/6') || s.contains('5ghz') || s.contains('6ghz')) {
      return 'wifi_5_6ghz';
    }
    if (s.contains('2.4')) return 'wifi_2_4ghz';
    return 'unknown';
  }

  static String sanitizeErrorCode(String? code, int? wireCode) {
    if (wireCode != null) {
      return '0x${wireCode.toRadixString(16).padLeft(2, '0').toUpperCase()}';
    }
    if (code == null || code.trim().isEmpty) return 'none';
    final clean = code.trim().replaceAll(RegExp(r'[^A-Za-z0-9_.-]'), '');
    if (clean.isEmpty) return 'unknown';
    return clean.length > 32 ? clean.substring(0, 32) : clean;
  }

  /// Scrubs local usernames and paths for any future opt-in crash reporter `beforeSend` hook.
  static String scrubPathsForCrashReport(String input) {
    var out = input;
    out = out.replaceAll(RegExp(r'/home/[^/\s"\x27]+'), '/home/<redacted>');
    out = out.replaceAll(RegExp(r'/Users/[^/\s"\x27]+'), '/Users/<redacted>');
    out = out.replaceAll(
      RegExp(r'[A-Za-z]:\\Users\\[^\\\s"\x27]+'),
      r'C:\Users\<redacted>',
    );
    out = out.replaceAll(
      RegExp(r'[A-Za-z]:/Users/[^/\s"\x27]+'),
      'C:/Users/<redacted>',
    );
    return out;
  }
}

typedef StatsHttpPoster = Future<bool> Function(Uri uri, Map<String, String> body);

/// Opt-in, default-OFF zero-PII stats client (#39, #40, Phase 8 Step B1).
///
/// Guarantees:
/// - Immediate no-op when compiled out via `--dart-define=DISABLE_TELEMETRY=true`
///   or Rust Cargo feature `disable-telemetry`.
/// - Immediate no-op when user has not explicitly opted in (`enabled == false`).
/// - Clean silent no-op when `endpointUrl` is empty or fails strict public-HTTPS validation.
/// - Follows only method-preserving `307`/`308` public-HTTPS redirects (max 2 hops).
class AnonymousStatsClient {
  final bool compiledOutOverride;
  final String endpointUrl;
  final StatsHttpPoster? _poster;

  AnonymousStatsClient({
    bool? compiledOut,
    String? endpointUrl,
    StatsHttpPoster? poster,
  })  : compiledOutOverride = compiledOut ?? BrandConfig.telemetryCompiledOut,
        endpointUrl = (endpointUrl ?? BrandConfig.statsEndpointUrl).trim(),
        _poster = poster;

  bool get isCompiledOut => compiledOutOverride;

  static bool isValidEndpointUrl(String url) {
    final trimmed = url.trim();
    if (trimmed.isEmpty) return false;
    return SafeHttp.isPublicHttpsUri(Uri.tryParse(trimmed));
  }

  bool get hasConfiguredEndpoint => isValidEndpointUrl(endpointUrl);

  /// Sends a single strict-schema stats event if and only if compiled in,
  /// explicitly opted in by the user, and configured with a public HTTPS endpoint.
  Future<bool> sendIfAllowed({
    required bool userOptedIn,
    required AnonymousStatsEvent event,
    String? endpointUrlOverride,
  }) async {
    final target = (endpointUrlOverride != null && endpointUrlOverride.trim().isNotEmpty)
        ? endpointUrlOverride.trim()
        : endpointUrl;
    if (isCompiledOut || !userOptedIn || !isValidEndpointUrl(target)) {
      return false;
    }
    final uri = Uri.parse(target);
    final payload = event.toJson();
    try {
      if (_poster != null) {
        return await _poster(uri, payload);
      }
      return await SafeHttp.postJson(
        uri,
        payload,
        userAgent: '${BrandConfig.appName}/${BrandConfig.appVersion}',
      );
    } catch (_) {
      return false;
    }
  }
}
