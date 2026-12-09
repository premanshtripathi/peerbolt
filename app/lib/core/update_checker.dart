import 'dart:convert';
import 'dart:io';

import 'brand_config.dart';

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

/// Parsed static `updates.json` manifest (#43b).
class UpdateManifest {
  final String latestVersion;
  final String? minRecommendedVersion;
  final UpdateUrgency urgency;
  final String message;
  final List<String> changelog;
  final Map<String, String> downloadUrls;
  final String? releasedAt;

  const UpdateManifest({
    required this.latestVersion,
    required this.urgency,
    required this.message,
    this.minRecommendedVersion,
    this.changelog = const <String>[],
    this.downloadUrls = const <String, String>{},
    this.releasedAt,
  });

  static String? _sanitizeHttpsUrl(dynamic raw) {
    if (raw is! String) return null;
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return null;
    final uri = Uri.tryParse(trimmed);
    if (uri == null || uri.scheme != 'https' || uri.host.isEmpty) {
      return null;
    }
    return trimmed;
  }

  static UpdateManifest? tryParseJson(Map<String, dynamic> json) {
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

    final downloads = <String, String>{};
    final rawDownloads = json['downloads'];
    if (rawDownloads is Map) {
      for (final entry in rawDownloads.entries) {
        final key = entry.key.toString().trim().toLowerCase();
        final safeUrl = _sanitizeHttpsUrl(entry.value);
        if (key.isNotEmpty && safeUrl != null) {
          downloads[key] = safeUrl;
        }
      }
    }

    final releasedAt = (json['released_at'] as String?)?.trim();

    return UpdateManifest(
      latestVersion: latestRaw,
      minRecommendedVersion: minRec,
      urgency: urgency,
      message: message,
      changelog: changelog,
      downloadUrls: downloads,
      releasedAt: (releasedAt != null && releasedAt.isNotEmpty) ? releasedAt : null,
    );
  }

  String downloadUrlForOs(String osKey, {String? fallbackUrl}) {
    final key = osKey.trim().toLowerCase();
    return downloadUrls[key] ??
        downloadUrls['default'] ??
        fallbackUrl ??
        BrandConfig.downloadsUrl;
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

  const UpdateCheckResult({
    required this.status,
    required this.currentVersion,
    this.manifest,
    this.effectiveUrgency = UpdateUrgency.info,
    this.belowMinRecommended = false,
    this.errorDetail,
  });

  bool get hasUpdate => status == UpdateCheckStatus.updateAvailable && manifest != null;

  String resolveDownloadUrl({String? osKey}) {
    final key = osKey ?? UpdateCheckerClient.currentPlatformKey();
    return manifest?.downloadUrlForOs(key) ?? BrandConfig.downloadsUrl;
  }
}

typedef UpdateManifestFetcher = Future<String?> Function(Uri uri);

/// Lightweight static JSON update manifest checker (#43b).
///
/// Privacy & offline guarantees:
/// - Zero device IDs, zero cookies, zero tracking query parameters.
/// - Immediate no-op when compiled out via `--dart-define=DISABLE_UPDATE_CHECK=true`.
/// - Silent no-op offline or when the manifest endpoint is unreachable/404.
class UpdateCheckerClient {
  static const int maxManifestBytes = 64 * 1024;

  final bool compiledOutOverride;
  final String manifestUrl;
  final String currentVersion;
  final UpdateManifestFetcher? _fetcher;

  UpdateCheckerClient({
    bool? compiledOut,
    String? manifestUrl,
    String? currentVersion,
    UpdateManifestFetcher? fetcher,
  })  : compiledOutOverride = compiledOut ?? BrandConfig.updateCheckCompiledOut,
        manifestUrl = (manifestUrl ?? BrandConfig.updatesManifestUrl).trim(),
        currentVersion = (currentVersion ?? BrandConfig.appVersion).trim(),
        _fetcher = fetcher;

  bool get isCompiledOut => compiledOutOverride;

  bool get hasValidManifestUrl {
    if (manifestUrl.isEmpty) return false;
    final uri = Uri.tryParse(manifestUrl);
    return uri != null && uri.scheme == 'https' && uri.host.isNotEmpty;
  }

  static String currentPlatformKey() {
    if (Platform.isAndroid) return 'android';
    if (Platform.isLinux) return 'linux';
    if (Platform.isWindows) return 'windows';
    if (Platform.isMacOS) return 'macos';
    if (Platform.isIOS) return 'ios';
    return 'default';
  }

  Future<UpdateCheckResult> check({
    required bool enabled,
    bool isManual = false,
  }) async {
    if (isCompiledOut) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.compiledOut,
        currentVersion: currentVersion,
      );
    }
    if (!isManual && !enabled) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.disabled,
        currentVersion: currentVersion,
      );
    }
    if (!hasValidManifestUrl) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.offlineOrError,
        currentVersion: currentVersion,
        errorDetail: 'Update manifest URL is not configured.',
      );
    }

    final localVer = SemVer.tryParse(currentVersion);
    if (localVer == null) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.offlineOrError,
        currentVersion: currentVersion,
        errorDetail: 'Unable to parse local app version.',
      );
    }

    try {
      final uri = Uri.parse(manifestUrl);
      final raw = _fetcher != null ? await _fetcher(uri) : await _defaultGet(uri);
      if (raw == null || raw.trim().isEmpty) {
        return UpdateCheckResult(
          status: UpdateCheckStatus.offlineOrError,
          currentVersion: currentVersion,
          errorDetail: 'Update manifest unavailable (offline or not yet published).',
        );
      }

      final decoded = jsonDecode(raw);
      if (decoded is! Map<String, dynamic>) {
        return UpdateCheckResult(
          status: UpdateCheckStatus.offlineOrError,
          currentVersion: currentVersion,
          errorDetail: 'Malformed update manifest.',
        );
      }

      final manifest = UpdateManifest.tryParseJson(decoded);
      if (manifest == null) {
        return UpdateCheckResult(
          status: UpdateCheckStatus.offlineOrError,
          currentVersion: currentVersion,
          errorDetail: 'Invalid version fields in update manifest.',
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
        );
      }

      return UpdateCheckResult(
        status: UpdateCheckStatus.upToDate,
        currentVersion: currentVersion,
        manifest: manifest,
      );
    } catch (_) {
      return UpdateCheckResult(
        status: UpdateCheckStatus.offlineOrError,
        currentVersion: currentVersion,
        errorDetail: 'Could not reach update server (offline or unreachable).',
      );
    }
  }

  static Future<String?> _defaultGet(Uri uri) async {
    final client = HttpClient()..connectionTimeout = const Duration(seconds: 4);
    try {
      final req = await client.getUrl(uri).timeout(const Duration(seconds: 4));
      req.headers.set(HttpHeaders.acceptHeader, 'application/json');
      req.headers.set(
        HttpHeaders.userAgentHeader,
        '${BrandConfig.appName}/${BrandConfig.appVersion}',
      );
      final resp = await req.close().timeout(const Duration(seconds: 4));
      if (resp.statusCode != HttpStatus.ok) {
        await resp.drain<void>();
        return null;
      }
      final chunks = <int>[];
      await for (final chunk in resp.timeout(const Duration(seconds: 4))) {
        if (chunks.length + chunk.length > maxManifestBytes) {
          return null;
        }
        chunks.addAll(chunk);
      }
      return utf8.decode(chunks);
    } finally {
      client.close(force: true);
    }
  }
}
