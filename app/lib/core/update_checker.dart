// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:io';

import 'brand_config.dart';
import 'safe_http.dart';

/// Advisory severity returned by `updates.json` (#43b).
enum UpdateUrgency {
  info,
  recommended,
  security;

  static UpdateUrgency parse(String? raw) {
    switch ((raw ?? '').trim().toLowerCase()) {
      case 'security':
      case 'critical':
        return UpdateUrgency.security;
      case 'recommended':
      case 'important':
        return UpdateUrgency.recommended;
      default:
        return UpdateUrgency.info;
    }
  }

  String get label {
    switch (this) {
      case UpdateUrgency.security:
        return 'Security Update';
      case UpdateUrgency.recommended:
        return 'Recommended Update';
      case UpdateUrgency.info:
        return 'Update Available';
    }
  }
}

/// Outcome of a single update check attempt.
enum UpdateCheckStatus {
  compiledOut,
  disabled,
  upToDate,
  updateAvailable,
  offlineOrError,
}

/// Strict SemVer 2.0 parser and comparator supporting pre-release identifiers.
class SemVer implements Comparable<SemVer> {
  final int major;
  final int minor;
  final int patch;
  final List<String> preRelease;

  const SemVer({
    required this.major,
    required this.minor,
    required this.patch,
    this.preRelease = const <String>[],
  });

  static final RegExp _pattern = RegExp(
    r'^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$',
  );

  static SemVer? tryParse(String? raw) {
    if (raw == null) return null;
    final match = _pattern.firstMatch(raw.trim());
    if (match == null) return null;
    final major = int.tryParse(match.group(1)!);
    final minor = int.tryParse(match.group(2)!);
    final patch = int.tryParse(match.group(3)!);
    if (major == null || minor == null || patch == null) return null;
    final preRaw = match.group(4);
    final pre = (preRaw == null || preRaw.isEmpty)
        ? const <String>[]
        : preRaw.split('.').where((s) => s.isNotEmpty).toList();
    return SemVer(major: major, minor: minor, patch: patch, preRelease: pre);
  }

  @override
  int compareTo(SemVer other) {
    if (major != other.major) return major.compareTo(other.major);
    if (minor != other.minor) return minor.compareTo(other.minor);
    if (patch != other.patch) return patch.compareTo(other.patch);

    // Stable release has higher precedence than pre-release of same version.
    if (preRelease.isEmpty && other.preRelease.isEmpty) return 0;
    if (preRelease.isEmpty) return 1;
    if (other.preRelease.isEmpty) return -1;

    final minLen =
        preRelease.length < other.preRelease.length ? preRelease.length : other.preRelease.length;
    for (var i = 0; i < minLen; i++) {
      final a = preRelease[i];
      final b = other.preRelease[i];
      if (a == b) continue;
      final aNum = int.tryParse(a);
      final bNum = int.tryParse(b);
      if (aNum != null && bNum != null) return aNum.compareTo(bNum);
      if (aNum != null) return -1; // numeric identifiers have lower precedence than non-numeric
      if (bNum != null) return 1;
      return a.compareTo(b);
    }
    return preRelease.length.compareTo(other.preRelease.length);
  }

  @override
  String toString() {
    final base = '$major.$minor.$patch';
    return preRelease.isEmpty ? base : '$base-${preRelease.join('.')}';
  }
}

/// Parsed static `updates.json` manifest (#43b, Phase 8 Step B1).
class UpdateManifest {
  final String latestVersion;
  final String? minRecommendedVersion;
  final UpdateUrgency urgency;
  final String message;
  final List<String> changelog;
  final Map<String, String> downloadUrls;
  final String? releasedAt;
  final bool signatureVerified;

  /// Cryptographically verified canonical service overrides (strictly ignored if unsigned).
  final String? canonicalSiteUrl;
  final String? issueTrackerUrl;
  final String? statsEndpointUrl;

  const UpdateManifest({
    required this.latestVersion,
    required this.urgency,
    required this.message,
    this.minRecommendedVersion,
    this.changelog = const <String>[],
    this.downloadUrls = const <String, String>{},
    this.releasedAt,
    this.signatureVerified = false,
    this.canonicalSiteUrl,
    this.issueTrackerUrl,
    this.statsEndpointUrl,
  });

  static UpdateManifest? tryParseJson(
    Map<String, dynamic> json, {
    bool signatureVerified = false,
  }) {
    final latestRaw = (json['latest_version'] as String?)?.trim();
    if (latestRaw == null || SemVer.tryParse(latestRaw) == null) {
      return null;
    }

    final minRecRaw = (json['min_recommended_version'] as String?)?.trim();
    final minRec =
        (minRecRaw != null && SemVer.tryParse(minRecRaw) != null) ? minRecRaw : null;

    final urgency = UpdateUrgency.parse(json['urgency'] as String?);
    final message = (json['message'] as String?)?.trim() ?? '';

    final changelog = <String>[];
    final rawChangelog = json['changelog'];
    if (rawChangelog is List) {
      for (final item in rawChangelog) {
        if (item is String && item.trim().isNotEmpty) {
          changelog.add(item.trim());
        }
      }
    } else if (rawChangelog is String && rawChangelog.trim().isNotEmpty) {
      for (final line in rawChangelog.split('\n')) {
        final cleaned = line.trim().replaceFirst(RegExp(r'^[-*•]\s*'), '');
        if (cleaned.isNotEmpty) changelog.add(cleaned);
      }
    }

    // Unsigned dev manifests are restricted to official hosts; Ed25519-verified manifests
    // may reference any valid public HTTPS host (supporting future peerbolt.org/.app moves).
    final hostFilter = signatureVerified ? null : BrandConfig.officialDownloadHosts;

    final downloads = <String, String>{};
    final rawDownloads = json['downloads'];
    if (rawDownloads is Map) {
      for (final entry in rawDownloads.entries) {
        final key = entry.key.toString().trim().toLowerCase();
        final safeUrl = SafeHttp.sanitizePublicHttpsUrl(
          entry.value,
          allowedHosts: key == 'android_play'
              ? const <String>{'play.google.com'}
              : hostFilter,
        );
        if (key.isNotEmpty && safeUrl != null) {
          downloads[key] = safeUrl;
        }
      }
    }

    final releasedAt = (json['released_at'] as String?)?.trim();

    // Canonical endpoint migration overrides are ONLY accepted from Ed25519-verified manifests.
    final canonicalSite = signatureVerified
        ? SafeHttp.sanitizePublicHttpsOrigin(json['canonical_site_url'])
        : null;
    final issueTracker = signatureVerified
        ? SafeHttp.sanitizePublicHttpsUrl(json['issue_tracker_url'])
        : null;
    final statsEndpoint = signatureVerified
        ? SafeHttp.sanitizePublicHttpsUrl(json['stats_endpoint_url'])
        : null;

    return UpdateManifest(
      latestVersion: latestRaw,
      minRecommendedVersion: minRec,
      urgency: urgency,
      message: message,
      changelog: changelog,
      downloadUrls: downloads,
      releasedAt: (releasedAt != null && releasedAt.isNotEmpty) ? releasedAt : null,
      signatureVerified: signatureVerified,
      canonicalSiteUrl: canonicalSite,
      issueTrackerUrl: issueTracker,
      statsEndpointUrl: statsEndpoint,
    );
  }

  String downloadUrlForOs(String osKey, {String? fallbackUrl}) {
    final key = osKey.trim().toLowerCase();
    // Play Store builds must strictly direct users to the Play Store listing, never external APKs.
    if (key == 'android_play') {
      return downloadUrls['android_play'] ?? BrandConfig.playStoreUrl;
    }
    return downloadUrls[key] ??
        downloadUrls['default'] ??
        fallbackUrl ??
        (canonicalSiteUrl != null ? '$canonicalSiteUrl/downloads' : BrandConfig.downloadsUrl);
  }
}

/// Result of comparing local app version against `updates.json`.
class UpdateCheckResult {
  final UpdateCheckStatus status;
  final String currentVersion;
  final UpdateManifest? manifest;
  final UpdateUrgency effectiveUrgency;
  final bool belowMinRecommended;
  final String? errorDetail;
  final bool skippedByCooldown;
  final bool notModified;
  final String? etag;
  final bool signatureVerified;
  final String? sourceUrl;
  final String? distributionChannel;

  const UpdateCheckResult({
    required this.status,
    required this.currentVersion,
    this.manifest,
    this.effectiveUrgency = UpdateUrgency.info,
    this.belowMinRecommended = false,
    this.errorDetail,
    this.skippedByCooldown = false,
    this.notModified = false,
    this.etag,
    this.signatureVerified = false,
    this.sourceUrl,
    this.distributionChannel,
  });

  bool get hasUpdate => status == UpdateCheckStatus.updateAvailable && manifest != null;

  String resolveDownloadUrl({String? osKey}) {
    final key = osKey ??
        UpdateCheckerClient.currentPlatformKey(
          distributionChannel: distributionChannel,
        );
    if (key.trim().toLowerCase() == 'android_play') {
      return manifest?.downloadUrlForOs('android_play') ?? BrandConfig.playStoreUrl;
    }
    return manifest?.downloadUrlForOs(key) ?? BrandConfig.downloadsUrl;
  }
}

typedef UpdateManifestFetcher = Future<String?> Function(Uri uri);
typedef UpdateManifestHttpFetcher = Future<SafeHttpResponse?> Function(
  Uri uri,
  String? ifNoneMatch,
);
typedef ManifestSignatureVerifier = bool Function(
  String pubkeyHex,
  String payloadJson,
  String sigB64,
);

/// Lightweight static JSON update manifest checker (#43b, Phase 8 Step B1).
///
/// Privacy, security & migration guarantees:
/// - Zero device IDs, zero cookies, zero tracking query parameters.
/// - Immediate no-op when compiled out via `--dart-define=DISABLE_UPDATE_CHECK=true`.
/// - 12-hour automatic startup cooldown (manual checks bypass cooldown) + `ETag` / `304`.
/// - Public-HTTPS-only bounded redirect following (max 2 hops) + `peerbolt.github.io` fallback mirror.
/// - Domain-separated Ed25519 signature verification when `publicKeyHex` is configured.
class UpdateCheckerClient {
  static const int maxManifestBytes = 64 * 1024;
  static const Duration defaultAutoCheckCooldown = Duration(hours: 12);

  final bool compiledOutOverride;
  final String manifestUrl;
  final String fallbackManifestUrl;
  final String currentVersion;
  final String publicKeyHex;
  final String distributionChannel;
  final UpdateManifestFetcher? _fetcher;
  final UpdateManifestHttpFetcher? _httpFetcher;
  final ManifestSignatureVerifier? _signatureVerifier;

  UpdateCheckerClient({
    bool? compiledOut,
    String? manifestUrl,
    String? fallbackManifestUrl,
    String? currentVersion,
    String? publicKeyHex,
    String? distributionChannel,
    UpdateManifestFetcher? fetcher,
    UpdateManifestHttpFetcher? httpFetcher,
    ManifestSignatureVerifier? signatureVerifier,
  })  : compiledOutOverride = compiledOut ?? BrandConfig.updateCheckCompiledOut,
        manifestUrl = (manifestUrl ?? BrandConfig.updatesManifestUrl).trim(),
        fallbackManifestUrl = (fallbackManifestUrl ??
                (manifestUrl == null ? BrandConfig.fallbackUpdatesManifestUrl : ''))
            .trim(),
        currentVersion = (currentVersion ?? BrandConfig.appVersion).trim(),
        publicKeyHex = (publicKeyHex ?? BrandConfig.updatesManifestPublicKeyHex).trim(),
        distributionChannel =
            (distributionChannel ?? BrandConfig.distributionChannel).trim().toLowerCase(),
        _fetcher = fetcher,
        _httpFetcher = httpFetcher,
        _signatureVerifier = signatureVerifier;

  bool get isCompiledOut => compiledOutOverride;

  bool get hasValidManifestUrl => _isValidPublicUrl(manifestUrl);

  static bool _isValidPublicUrl(String url) {
    if (url.isEmpty) return false;
    return SafeHttp.isPublicHttpsUri(Uri.tryParse(url));
  }

  static String currentPlatformKey({String? distributionChannel}) {
    final channel = (distributionChannel ?? BrandConfig.distributionChannel).trim().toLowerCase();
    if (Platform.isAndroid) {
      return channel == 'play' ? 'android_play' : 'android';
    }
    if (Platform.isLinux) return 'linux';
    if (Platform.isWindows) return 'windows';
    if (Platform.isMacOS) return 'macos';
    if (Platform.isIOS) return 'ios';
    return 'default';
  }

  Future<UpdateCheckResult> check({
    required bool enabled,
    bool isManual = false,
    DateTime? lastCheckedAt,
    String? cachedEtag,
    Duration cooldown = defaultAutoCheckCooldown,
    DateTime? now,
    String? primaryManifestUrlOverride,
  }) async {
    if (isCompiledOut) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.compiledOut,
        currentVersion: currentVersion,
        distributionChannel: distributionChannel,
      );
    }
    if (!isManual && !enabled) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.disabled,
        currentVersion: currentVersion,
        distributionChannel: distributionChannel,
      );
    }

    final effectiveNow = now ?? DateTime.now().toUtc();
    if (!isManual && lastCheckedAt != null) {
      final elapsed = effectiveNow.difference(lastCheckedAt.toUtc());
      if (!elapsed.isNegative && elapsed < cooldown) {
        return UpdateCheckResult(
          status: UpdateCheckStatus.upToDate,
          currentVersion: currentVersion,
          skippedByCooldown: true,
          etag: cachedEtag,
          distributionChannel: distributionChannel,
        );
      }
    }

    final candidates = <String>[];
    final overrideUrl = (primaryManifestUrlOverride ?? '').trim();
    if (_isValidPublicUrl(overrideUrl)) {
      candidates.add(overrideUrl);
    }
    if (_isValidPublicUrl(manifestUrl) && !candidates.contains(manifestUrl)) {
      candidates.add(manifestUrl);
    }
    if (_isValidPublicUrl(fallbackManifestUrl) &&
        !candidates.contains(fallbackManifestUrl)) {
      candidates.add(fallbackManifestUrl);
    }

    if (candidates.isEmpty) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.offlineOrError,
        currentVersion: currentVersion,
        errorDetail: 'Update manifest URL is not configured.',
        distributionChannel: distributionChannel,
      );
    }

    final localVer = SemVer.tryParse(currentVersion);
    if (localVer == null) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.offlineOrError,
        currentVersion: currentVersion,
        errorDetail: 'Unable to parse local app version.',
        distributionChannel: distributionChannel,
      );
    }

    String lastError = 'Could not reach update server (offline or unreachable).';
    for (var i = 0; i < candidates.length; i++) {
      final candidate = candidates[i];
      // Only send cached ETag to the primary candidate
      final etagToSend = (i == 0) ? cachedEtag : null;
      final attempt = await _fetchAndEvaluate(
        candidateUrl: candidate,
        localVer: localVer,
        ifNoneMatch: etagToSend,
      );
      if (attempt.status != UpdateCheckStatus.offlineOrError) {
        return attempt;
      }
      if (attempt.errorDetail != null && attempt.errorDetail!.isNotEmpty) {
        lastError = attempt.errorDetail!;
      }
    }

    return UpdateCheckResult(
      status: UpdateCheckStatus.offlineOrError,
      currentVersion: currentVersion,
      errorDetail: lastError,
      distributionChannel: distributionChannel,
    );
  }

  Future<UpdateCheckResult> _fetchAndEvaluate({
    required String candidateUrl,
    required SemVer localVer,
    required String? ifNoneMatch,
  }) async {
    try {
      final uri = Uri.parse(candidateUrl);
      String? raw;
      String? responseEtag;

      if (_httpFetcher != null) {
        final resp = await _httpFetcher(uri, ifNoneMatch);
        if (resp == null) {
          return UpdateCheckResult(
            status: UpdateCheckStatus.offlineOrError,
            currentVersion: currentVersion,
            errorDetail: 'Update manifest unavailable (offline or not yet published).',
            sourceUrl: candidateUrl,
            distributionChannel: distributionChannel,
          );
        }
        if (resp.statusCode == HttpStatus.notModified) {
          return UpdateCheckResult(
            status: UpdateCheckStatus.upToDate,
            currentVersion: currentVersion,
            notModified: true,
            etag: resp.etag ?? ifNoneMatch,
            sourceUrl: candidateUrl,
            distributionChannel: distributionChannel,
          );
        }
        if (resp.statusCode != HttpStatus.ok) {
          return UpdateCheckResult(
            status: UpdateCheckStatus.offlineOrError,
            currentVersion: currentVersion,
            errorDetail: 'Update manifest HTTP ${resp.statusCode}.',
            sourceUrl: candidateUrl,
            distributionChannel: distributionChannel,
          );
        }
        raw = resp.body;
        responseEtag = resp.etag;
      } else if (_fetcher != null) {
        raw = await _fetcher(uri);
      } else {
        final resp = await SafeHttp.getText(
          uri,
          ifNoneMatch: ifNoneMatch,
          maxBytes: maxManifestBytes,
          userAgent: '${BrandConfig.appName}/${BrandConfig.appVersion}',
        );
        if (resp == null) {
          return UpdateCheckResult(
            status: UpdateCheckStatus.offlineOrError,
            currentVersion: currentVersion,
            errorDetail: 'Update manifest unavailable (offline or not yet published).',
            sourceUrl: candidateUrl,
            distributionChannel: distributionChannel,
          );
        }
        if (resp.statusCode == HttpStatus.notModified) {
          return UpdateCheckResult(
            status: UpdateCheckStatus.upToDate,
            currentVersion: currentVersion,
            notModified: true,
            etag: resp.etag ?? ifNoneMatch,
            sourceUrl: candidateUrl,
            distributionChannel: distributionChannel,
          );
        }
        if (resp.statusCode != HttpStatus.ok) {
          return UpdateCheckResult(
            status: UpdateCheckStatus.offlineOrError,
            currentVersion: currentVersion,
            errorDetail: 'Update manifest unavailable (HTTP ${resp.statusCode}).',
            sourceUrl: candidateUrl,
            distributionChannel: distributionChannel,
          );
        }
        raw = resp.body;
        responseEtag = resp.etag;
      }

      if (raw == null || raw.trim().isEmpty) {
        return UpdateCheckResult(
          status: UpdateCheckStatus.offlineOrError,
          currentVersion: currentVersion,
          errorDetail: 'Update manifest unavailable (offline or not yet published).',
          sourceUrl: candidateUrl,
          distributionChannel: distributionChannel,
        );
      }

      final decoded = jsonDecode(raw);
      if (decoded is! Map<String, dynamic>) {
        return UpdateCheckResult(
          status: UpdateCheckStatus.offlineOrError,
          currentVersion: currentVersion,
          errorDetail: 'Malformed update manifest.',
          sourceUrl: candidateUrl,
          distributionChannel: distributionChannel,
        );
      }

      final requireSignature = publicKeyHex.isNotEmpty;
      final isSignedEnvelope =
          decoded['payload_json'] is String && decoded['signature_b64'] is String;

      Map<String, dynamic> payloadMap;
      bool signatureVerified = false;

      if (isSignedEnvelope) {
        final payloadStr = decoded['payload_json'] as String;
        final sigB64 = decoded['signature_b64'] as String;
        if (requireSignature) {
          final verifier = _signatureVerifier;
          if (verifier == null || !verifier(publicKeyHex, payloadStr, sigB64)) {
            return UpdateCheckResult(
              status: UpdateCheckStatus.offlineOrError,
              currentVersion: currentVersion,
              errorDetail: 'Update manifest signature verification failed.',
              sourceUrl: candidateUrl,
              distributionChannel: distributionChannel,
            );
          }
          signatureVerified = true;
        }
        final inner = jsonDecode(payloadStr);
        if (inner is! Map<String, dynamic>) {
          return UpdateCheckResult(
            status: UpdateCheckStatus.offlineOrError,
            currentVersion: currentVersion,
            errorDetail: 'Malformed signed update manifest payload.',
            sourceUrl: candidateUrl,
            distributionChannel: distributionChannel,
          );
        }
        payloadMap = inner;
      } else {
        if (requireSignature) {
          return UpdateCheckResult(
            status: UpdateCheckStatus.offlineOrError,
            currentVersion: currentVersion,
            errorDetail: 'Unsigned update manifest rejected (signature required).',
            sourceUrl: candidateUrl,
            distributionChannel: distributionChannel,
          );
        }
        payloadMap = decoded;
      }

      final manifest = UpdateManifest.tryParseJson(
        payloadMap,
        signatureVerified: signatureVerified,
      );
      if (manifest == null) {
        return UpdateCheckResult(
          status: UpdateCheckStatus.offlineOrError,
          currentVersion: currentVersion,
          errorDetail: 'Invalid version fields in update manifest.',
          sourceUrl: candidateUrl,
          distributionChannel: distributionChannel,
        );
      }

      final latestVer = SemVer.tryParse(manifest.latestVersion)!;
      final minRecVer = SemVer.tryParse(manifest.minRecommendedVersion);
      final belowMin = minRecVer != null && localVer.compareTo(minRecVer) < 0;

      if (latestVer.compareTo(localVer) > 0) {
        var effective = manifest.urgency;
        if (belowMin && effective == UpdateUrgency.info) {
          effective = UpdateUrgency.recommended;
        }
        return UpdateCheckResult(
          status: UpdateCheckStatus.updateAvailable,
          currentVersion: currentVersion,
          manifest: manifest,
          effectiveUrgency: effective,
          belowMinRecommended: belowMin,
          etag: responseEtag,
          signatureVerified: signatureVerified,
          sourceUrl: candidateUrl,
          distributionChannel: distributionChannel,
        );
      }

      return UpdateCheckResult(
        status: UpdateCheckStatus.upToDate,
        currentVersion: currentVersion,
        manifest: manifest,
        etag: responseEtag,
        signatureVerified: signatureVerified,
        sourceUrl: candidateUrl,
        distributionChannel: distributionChannel,
      );
    } catch (_) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.offlineOrError,
        currentVersion: currentVersion,
        errorDetail: 'Could not reach update server (offline or unreachable).',
        sourceUrl: candidateUrl,
        distributionChannel: distributionChannel,
      );
    }
  }
}
