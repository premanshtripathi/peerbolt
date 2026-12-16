// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:io';

/// Response returned by [SafeHttp.getText].
class SafeHttpResponse {
  final int statusCode;
  final String? body;
  final String? etag;
  final Uri finalUri;

  const SafeHttpResponse({
    required this.statusCode,
    required this.finalUri,
    this.body,
    this.etag,
  });
}

/// Hardened HTTPS-only transport helper for PeerBolt's lightweight API calls (Phase 8 Step B1).
///
/// Security guarantees:
/// - Strict `https://` only (blocks `http://`, `file://`, `javascript:`, etc.).
/// - Rejects loopback, private LAN, link-local, CGNAT, ULA, and local hostnames (anti-SSRF).
/// - Disables automatic `HttpClient` redirects and enforces bounded manual redirect validation
///   (`301`/`302`/`307`/`308` for GET, method-preserving `307`/`308` only for POST).
/// - Enforces strict timeouts and byte caps on responses.
class SafeHttp {
  static const int defaultMaxRedirects = 2;
  static const Duration defaultTimeout = Duration(seconds: 4);

  /// Returns `true` iff [uri] is a valid, public `https://` URL with no credentials
  /// and no private/loopback/local host target.
  static bool isPublicHttpsUri(Uri? uri) {
    if (uri == null) return false;
    if (uri.scheme != 'https') return false;
    if (uri.userInfo.isNotEmpty) return false;
    if (uri.hasPort && (uri.port <= 0 || uri.port > 65535)) return false;

    final host = uri.host.trim().toLowerCase();
    if (host.isEmpty) return false;
    if (host.contains(RegExp(r'\s'))) return false;

    // Reject well-known local/internal hostnames
    if (host == 'localhost' ||
        host.endsWith('.localhost') ||
        host.endsWith('.local') ||
        host.endsWith('.internal') ||
        host.endsWith('.lan') ||
        host.endsWith('.home.arpa')) {
      return false;
    }

    // Check IP literals (IPv4 & IPv6)
    final ip = InternetAddress.tryParse(host);
    if (ip != null) {
      return !_isNonPublicIp(ip);
    }

    // Require at least one dot for public DNS names (rejects bare intranet hostnames)
    if (!host.contains('.') || host.startsWith('.') || host.endsWith('.')) {
      return false;
    }

    return true;
  }

  /// Normalizes a public HTTPS origin (scheme + host + optional non-default port) without trailing slash.
  static String? sanitizePublicHttpsOrigin(dynamic raw) {
    if (raw is! String) return null;
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return null;
    final uri = Uri.tryParse(trimmed);
    if (!isPublicHttpsUri(uri)) return null;
    final u = uri!;
    final portSuffix = (u.hasPort && u.port != 443) ? ':${u.port}' : '';
    return 'https://${u.host.toLowerCase()}$portSuffix';
  }

  /// Sanitizes a full public HTTPS URL, optionally restricting its host to [allowedHosts].
  static String? sanitizePublicHttpsUrl(
    dynamic raw, {
    Set<String>? allowedHosts,
  }) {
    if (raw is! String) return null;
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return null;
    final uri = Uri.tryParse(trimmed);
    if (!isPublicHttpsUri(uri)) return null;
    if (allowedHosts != null && !allowedHosts.contains(uri!.host.toLowerCase())) {
      return null;
    }
    return trimmed;
  }

  static bool _isNonPublicIp(InternetAddress addr) {
    final bytes = addr.rawAddress;
    if (bytes.length == 4) {
      return _isNonPublicIpv4Bytes(bytes[0], bytes[1], bytes[2], bytes[3]);
    }
    if (bytes.length == 16) {
      // Unspecified (::)
      if (bytes.every((b) => b == 0)) return true;
      // Loopback (::1)
      var isLoopback = true;
      for (var i = 0; i < 15; i++) {
        if (bytes[i] != 0) {
          isLoopback = false;
          break;
        }
      }
      if (isLoopback && bytes[15] == 1) return true;
      // Unique local (fc00::/7)
      if ((bytes[0] & 0xFE) == 0xFC) return true;
      // Link-local (fe80::/10)
      if (bytes[0] == 0xFE && (bytes[1] & 0xC0) == 0x80) return true;
      // Multicast (ff00::/8)
      if (bytes[0] == 0xFF) return true;
      // IPv4-mapped IPv6 (::ffff:a.b.c.d)
      var isV4Mapped = true;
      for (var i = 0; i < 10; i++) {
        if (bytes[i] != 0) {
          isV4Mapped = false;
          break;
        }
      }
      if (isV4Mapped && bytes[10] == 0xFF && bytes[11] == 0xFF) {
        return _isNonPublicIpv4Bytes(bytes[12], bytes[13], bytes[14], bytes[15]);
      }
      return false;
    }
    return true;
  }

  static bool _isNonPublicIpv4Bytes(int b0, int b1, int b2, int b3) {
    if (b0 == 0) return true; // 0.0.0.0/8
    if (b0 == 10) return true; // 10.0.0.0/8
    if (b0 == 100 && (b1 & 0xC0) == 64) return true; // 100.64.0.0/10 CGNAT
    if (b0 == 127) return true; // 127.0.0.0/8 loopback
    if (b0 == 169 && b1 == 254) return true; // 169.254.0.0/16 link-local
    if (b0 == 172 && (b1 & 0xF0) == 16) return true; // 172.16.0.0/12
    if (b0 == 192 && b1 == 0 && b2 == 0) return true; // 192.0.0.0/24
    if (b0 == 192 && b1 == 168) return true; // 192.168.0.0/16
    if (b0 == 198 && (b1 & 0xFE) == 18) return true; // 198.18.0.0/15
    if (b0 >= 224) return true; // multicast + reserved + broadcast
    return false;
  }

  /// Performs a hardened `GET` request with bounded public-HTTPS redirect validation,
  /// optional `If-None-Match` (`304 Not Modified`), and a strict byte cap.
  static Future<SafeHttpResponse?> getText(
    Uri initialUri, {
    String? ifNoneMatch,
    int maxBytes = 64 * 1024,
    int maxRedirects = defaultMaxRedirects,
    Duration timeout = defaultTimeout,
    String? userAgent,
    bool allowLoopbackForTest = false,
  }) async {
    bool uriAllowed(Uri u) => allowLoopbackForTest
        ? (u.scheme == 'http' || u.scheme == 'https')
        : isPublicHttpsUri(u);

    if (!uriAllowed(initialUri)) return null;

    final client = HttpClient()..connectionTimeout = timeout;
    try {
      var current = initialUri;
      for (var hop = 0; hop <= maxRedirects; hop++) {
        final req = await client.getUrl(current).timeout(timeout);
        req.followRedirects = false;
        req.headers.set(HttpHeaders.acceptHeader, 'application/json');
        if (userAgent != null && userAgent.isNotEmpty) {
          req.headers.set(HttpHeaders.userAgentHeader, userAgent);
        }
        if (ifNoneMatch != null && ifNoneMatch.trim().isNotEmpty) {
          req.headers.set(HttpHeaders.ifNoneMatchHeader, ifNoneMatch.trim());
        }

        final resp = await req.close().timeout(timeout);
        final status = resp.statusCode;

        if (status == HttpStatus.movedPermanently ||
            status == HttpStatus.found ||
            status == HttpStatus.temporaryRedirect ||
            status == HttpStatus.permanentRedirect) {
          final loc = resp.headers.value(HttpHeaders.locationHeader);
          await resp.drain<void>();
          if (loc == null || loc.trim().isEmpty || hop == maxRedirects) {
            return null;
          }
          final next = current.resolve(loc.trim());
          // Even in loopback test mode, always forbid HTTPS -> HTTP downgrades.
          if (current.scheme == 'https' && next.scheme != 'https') {
            return null;
          }
          if (!uriAllowed(next)) return null;
          current = next;
          continue;
        }

        final etag = resp.headers.value(HttpHeaders.etagHeader)?.trim();
        if (status == HttpStatus.notModified) {
          await resp.drain<void>();
          return SafeHttpResponse(
            statusCode: status,
            finalUri: current,
            etag: etag ?? ifNoneMatch,
          );
        }

        if (status != HttpStatus.ok) {
          await resp.drain<void>();
          return SafeHttpResponse(statusCode: status, finalUri: current);
        }

        final chunks = <int>[];
        await for (final chunk in resp.timeout(timeout)) {
          if (chunks.length + chunk.length > maxBytes) {
            return null;
          }
          chunks.addAll(chunk);
        }
        return SafeHttpResponse(
          statusCode: status,
          finalUri: current,
          body: utf8.decode(chunks),
          etag: etag,
        );
      }
      return null;
    } finally {
      client.close(force: true);
    }
  }

  /// Performs a hardened JSON `POST` request.
  ///
  /// Only follows method-preserving `307`/`308` redirects over public `https://`
  /// (never `301`/`302`, which drop POST payloads).
  static Future<bool> postJson(
    Uri initialUri,
    Map<String, String> payload, {
    int maxRedirects = defaultMaxRedirects,
    Duration timeout = defaultTimeout,
    String? userAgent,
    bool allowLoopbackForTest = false,
  }) async {
    bool uriAllowed(Uri u) => allowLoopbackForTest
        ? (u.scheme == 'http' || u.scheme == 'https')
        : isPublicHttpsUri(u);

    if (!uriAllowed(initialUri)) return false;

    final bodyBytes = utf8.encode(jsonEncode(payload));
    final client = HttpClient()..connectionTimeout = timeout;
    try {
      var current = initialUri;
      for (var hop = 0; hop <= maxRedirects; hop++) {
        final req = await client.postUrl(current).timeout(timeout);
        req.followRedirects = false;
        req.headers.contentType = ContentType.json;
        req.headers.contentLength = bodyBytes.length;
        if (userAgent != null && userAgent.isNotEmpty) {
          req.headers.set(HttpHeaders.userAgentHeader, userAgent);
        }
        req.add(bodyBytes);

        final resp = await req.close().timeout(timeout);
        final status = resp.statusCode;
        await resp.drain<void>();

        if (status == HttpStatus.temporaryRedirect ||
            status == HttpStatus.permanentRedirect) {
          final loc = resp.headers.value(HttpHeaders.locationHeader);
          if (loc == null || loc.trim().isEmpty || hop == maxRedirects) {
            return false;
          }
          final next = current.resolve(loc.trim());
          if (current.scheme == 'https' && next.scheme != 'https') {
            return false;
          }
          if (!uriAllowed(next)) return false;
          current = next;
          continue;
        }

        return status >= 200 && status < 300;
      }
      return false;
    } finally {
      client.close(force: true);
    }
  }
}
