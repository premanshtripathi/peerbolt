/// Centralized product branding, web URLs, and compile-time privacy flags (#39, #40, #41).
///
/// Keeping all product-name and `<newname>.premansh.in` URLs in one file ensures
/// the Phase 7 rebrand (#42) and Phase 8 website/API cutover (#49) require zero
/// scattered string hunts across the codebase.
class BrandConfig {
  static const String appName = 'Straight Send';
  static const String appVersion = '0.0.1-dev';

  /// Public project site host (override via `--dart-define=SITE_DOMAIN=...`).
  static const String siteDomain = String.fromEnvironment(
    'SITE_DOMAIN',
    defaultValue: 'straightsend.premansh.in',
  );

  static String get websiteUrl => 'https://$siteDomain';
  static String get privacyPolicyUrl => 'https://$siteDomain/privacy';
  static String get downloadsUrl => 'https://$siteDomain/downloads';

  /// Public issue tracker URL for one-tap "Report an Issue" (#41f / F8).
  static const String issueTrackerUrl = String.fromEnvironment(
    'ISSUE_TRACKER_URL',
    defaultValue: 'https://github.com/premanshtripathi/secure-share/issues/new',
  );
  static const String _updatesManifestUrlOverride = String.fromEnvironment(
    'UPDATES_MANIFEST_URL',
    defaultValue: '',
  );

  static String get updatesManifestUrl => _updatesManifestUrlOverride.isNotEmpty
      ? _updatesManifestUrlOverride
      : 'https://$siteDomain/updates.json';

  /// Compile-time kill switch for distro packagers (Flathub, AUR, Debian) (#43b).
  /// Pass `--dart-define=DISABLE_UPDATE_CHECK=true` to compile out all update manifest requests.
  static const bool updateCheckCompiledOut = bool.fromEnvironment(
    'DISABLE_UPDATE_CHECK',
    defaultValue: false,
  );

  /// Compile-time kill switch for distro packagers (Flathub, AUR, Debian) (#39).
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
