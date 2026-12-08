import 'dart:convert';
import 'dart:io';

import 'brand_config.dart';

/// Strict zero-PII coarse-bucket analytics event (#40).
///
/// Only the 7 allowlisted coarse fields below can ever be serialized:
/// `app_ver`, `os`, `event`, `error_code`, `transport`, `size_bucket`, `speed_bucket`.
/// Zero filenames, file paths, IP addresses, SSIDs, or device/peer identifiers.
class AnonymousStatsEvent {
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

  Map<String, String> toJson() => <String, String>{
        'app_ver': appVer,
        'os': os,
        'event': event,
        'error_code': errorCode,
        'transport': transport,
        'size_bucket': sizeBucket,
        'speed_bucket': speedBucket,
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

/// Opt-in, default-OFF zero-PII stats client (#39, #40).
///
/// Guarantees:
/// - Immediate no-op when compiled out via `--dart-define=DISABLE_TELEMETRY=true`
///   or Rust Cargo feature `disable-telemetry`.
/// - Immediate no-op when user has not explicitly opted in (`enabled == false`).
/// - Clean silent no-op when `endpointUrl` is empty or not `https://`.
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

  bool get hasConfiguredEndpoint {
    if (endpointUrl.isEmpty) return false;
    final uri = Uri.tryParse(endpointUrl);
    return uri != null && uri.scheme == 'https' && uri.host.isNotEmpty;
  }

  /// Sends a single strict-schema stats event if and only if compiled in,
  /// explicitly opted in by the user, and configured with an HTTPS endpoint.
  Future<bool> sendIfAllowed({
    required bool userOptedIn,
    required AnonymousStatsEvent event,
  }) async {
    if (isCompiledOut || !userOptedIn || !hasConfiguredEndpoint) {
      return false;
    }
    final uri = Uri.parse(endpointUrl);
    final payload = event.toJson();
    try {
      if (_poster != null) {
        return await _poster(uri, payload);
      }
      return await _defaultPost(uri, payload);
    } catch (_) {
      return false;
    }
  }

  static Future<bool> _defaultPost(Uri uri, Map<String, String> payload) async {
    final client = HttpClient()..connectionTimeout = const Duration(seconds: 4);
    try {
      final req = await client.postUrl(uri).timeout(const Duration(seconds: 4));
      req.headers.contentType = ContentType.json;
      req.headers.set('User-Agent', '${BrandConfig.appName}/${BrandConfig.appVersion}');
      req.write(jsonEncode(payload));
      final resp = await req.close().timeout(const Duration(seconds: 4));
      await resp.drain<void>();
      return resp.statusCode >= 200 && resp.statusCode < 300;
    } finally {
      client.close(force: true);
    }
  }
}
