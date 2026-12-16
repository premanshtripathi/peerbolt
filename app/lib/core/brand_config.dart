// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

/// Centralized product branding, web URLs, and compile-time privacy flags (#39, #40, #41, Phase 8 Step B1).
///
/// Keeping all product-name, repository, and site URLs in one file ensures
/// future website domain moves (`peerbolt.org` / `.app`) and GitHub org moves
/// (`github.com/peerbolt/peerbolt`) stay clean and centrally managed.
class BrandConfig {
  static const String appName = 'PeerBolt';
  static const String appVersion = '0.0.1-dev';

  /// Distribution channel (`github`, `play`, `fdroid`, `direct`).
  static const String distributionChannel = String.fromEnvironment(
    'DISTRIBUTION_CHANNEL',
    defaultValue: 'github',
  );

  static bool get isPlayDistribution =>
      distributionChannel.trim().toLowerCase() == 'play';

  static bool get isFdroidDistribution =>
      distributionChannel.trim().toLowerCase() == 'fdroid';

  /// Official Google Play Store listing URL (used exclusively by Play builds for updates).
  static const String playStoreUrl =
      'https://play.google.com/store/apps/details?id=in.premansh.peerbolt';

  /// Public project site host (override via `--dart-define=SITE_DOMAIN=...`).
  static const String siteDomain = String.fromEnvironment(
    'SITE_DOMAIN',
    defaultValue: 'peerbolt.premansh.in',
  );

  /// Source repository URL (override via `--dart-define=REPO_URL=...` when migrating orgs).
  static const String repoUrl = String.fromEnvironment(
    'REPO_URL',
    defaultValue: 'https://github.com/premanshtripathi/peerbolt',
  );

  static String get websiteUrl => 'https://$siteDomain';
  static String get privacyPolicyUrl => 'https://$siteDomain/privacy';
  static String get downloadsUrl => 'https://$siteDomain/downloads';

  /// Public issue tracker URL for one-tap "Report an Issue" (#41f / F8).
  static const String _issueTrackerUrlOverride = String.fromEnvironment(
    'ISSUE_TRACKER_URL',
    defaultValue: '',
  );

  static String get issueTrackerUrl => _issueTrackerUrlOverride.isNotEmpty
      ? _issueTrackerUrlOverride
      : '$repoUrl/issues/new';

  static const String _updatesManifestUrlOverride = String.fromEnvironment(
    'UPDATES_MANIFEST_URL',
    defaultValue: '',
  );

  static String get updatesManifestUrl => _updatesManifestUrlOverride.isNotEmpty
      ? _updatesManifestUrlOverride
      : 'https://$siteDomain/updates.json';

  /// Secondary fallback mirror hosted under the reserved `github.com/peerbolt` org.
  /// Used only if the primary manifest URL is unreachable/unavailable.
  static const String fallbackUpdatesManifestUrl = String.fromEnvironment(
    'FALLBACK_UPDATES_MANIFEST_URL',
    defaultValue: 'https://peerbolt.github.io/updates.json',
  );

  /// Optional 64-char hex Ed25519 public key for verifying signed `updates.json` envelopes.
  /// When non-empty (production builds), unsigned or invalidly signed manifests are rejected.
  static const String updatesManifestPublicKeyHex = String.fromEnvironment(
    'UPDATES_MANIFEST_PUBKEY_HEX',
    defaultValue: '',
  );

  /// Official download hosts allowed for unsigned/dev manifests (signed manifests
  /// verified by Ed25519 may point to any valid public HTTPS host for seamless domain moves).
  static const Set<String> officialDownloadHosts = <String>{
    'peerbolt.premansh.in',
    'peerbolt.github.io',
    'github.com',
    'play.google.com',
    'f-droid.org',
  };

  /// Compile-time kill switch for distro packagers (Flathub, AUR, Debian, F-Droid) (#43b).
  /// Pass `--dart-define=DISABLE_UPDATE_CHECK=true` to compile out all update manifest requests.
  static const bool updateCheckCompiledOut = bool.fromEnvironment(
    'DISABLE_UPDATE_CHECK',
    defaultValue: false,
  );

  /// Compile-time kill switch for distro packagers (Flathub, AUR, Debian, F-Droid) (#39).
  /// Pass `--dart-define=DISABLE_TELEMETRY=true` to compile out all optional stats networking.
  static const bool telemetryCompiledOut = bool.fromEnvironment(
    'DISABLE_TELEMETRY',
    defaultValue: false,
  );

  /// Optional HTTPS endpoint for opt-in zero-PII stats (#40).
  /// Stays empty (clean silent no-op) until deployed in Phase 8 (#49).
  static const String statsEndpointUrl = String.fromEnvironment(
    'STATS_ENDPOINT_URL',
    defaultValue: '',
  );
}
