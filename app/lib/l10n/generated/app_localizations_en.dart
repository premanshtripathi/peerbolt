// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String get navNearby => 'Nearby';

  @override
  String get navTransfers => 'Transfers';

  @override
  String get navTrusted => 'Trusted';

  @override
  String get navSettings => 'Settings';

  @override
  String get actionCancel => 'Cancel';

  @override
  String get actionSave => 'Save';

  @override
  String get actionClose => 'Close';

  @override
  String get actionNext => 'Next';

  @override
  String get actionBack => 'Back';

  @override
  String get actionSkipForNow => 'Skip for now';

  @override
  String get actionStartSending => 'Start Sending';

  @override
  String get actionAccept => 'Accept';

  @override
  String get actionDecline => 'Decline';

  @override
  String get actionUpdate => 'Update';

  @override
  String get actionLater => 'Later';

  @override
  String get actionReview => 'Review';

  @override
  String get actionDismiss => 'Dismiss';

  @override
  String get actionOk => 'OK';

  @override
  String get actionCopyLink => 'Copy Link';

  @override
  String get actionOpen => 'Open';

  @override
  String get dragDropTitle => 'Drop files or folders to share';

  @override
  String get dragDropSubtitle =>
      'Release anywhere to stage and pick a nearby device';

  @override
  String statsPromptTitle(String appName) {
    return 'Help Improve $appName (Optional)';
  }

  @override
  String get statsPromptBody =>
      'Offline-first P2P by default. Optional anonymous stats send only coarse metrics (app version, OS, transport type, error code, size/speed bucket) — never filenames, IPs, SSIDs, or device IDs.';

  @override
  String get statsPromptNoThanks => 'No Thanks';

  @override
  String get statsPromptEnable => 'Enable Anonymous Stats';

  @override
  String stalePartialsBanner(int count, String size) {
    return '$count incomplete transfer(s) older than 7 days ($size)';
  }

  @override
  String get incomingKindClipboard => 'Clipboard';

  @override
  String get incomingKindFiles => 'Incoming';

  @override
  String incomingFromSender(String kind, String senderName) {
    return '$kind from $senderName';
  }

  @override
  String itemsAndSize(int count, String size) {
    return '$count item(s) · $size';
  }

  @override
  String quickSetupTitle(int step, int total) {
    return 'Quick Setup ($step/$total)';
  }

  @override
  String onboardingWelcomeTitle(String appName) {
    return 'Welcome to $appName';
  }

  @override
  String get onboardingWelcomeBody =>
      'Fast, end-to-end encrypted local file sharing directly between your devices — no cloud, no accounts, no cables required.';

  @override
  String get onboardingDeviceNameLabel => 'This Device\'s Name';

  @override
  String get onboardingDeviceNameHelper =>
      'Shown to nearby devices on your local network';

  @override
  String get onboardingCameraPrivacyNote =>
      'Privacy first: Camera access is never requested up front — only when you tap Scan QR.';

  @override
  String get onboardingNotificationsTitle => 'Notifications';

  @override
  String get onboardingNotificationsBody =>
      'Allow notifications so you see incoming transfer requests, pairing verification codes, and live background transfer progress.';

  @override
  String get onboardingNotificationsWhyTitle => 'Why Android needs this';

  @override
  String get onboardingNotificationsWhyBody =>
      '• Accept or decline incoming transfers right from your notification shade.\n• Keeps large foreground transfers alive when switching apps or locking your screen.';

  @override
  String get onboardingNotificationsAllow => 'Allow Notifications';

  @override
  String get onboardingNotificationsEnabled => 'Notifications Enabled';

  @override
  String get onboardingStatusAllowed => 'Allowed';

  @override
  String get onboardingStatusNotAllowed => 'Not allowed';

  @override
  String get onboardingStorageTitle => 'Storage & Receive Folder';

  @override
  String get onboardingStorageAndroidBody =>
      'Choose a receive folder so PeerBolt can save, overwrite, and list all files cleanly. Android blocks selecting Internal Storage root or the root Download folder — select a subfolder such as Download/PeerBolt (create it if needed).';

  @override
  String get onboardingStorageDesktopBody =>
      'Incoming files are saved to the folder below. Keep the default or choose another folder now.';

  @override
  String get onboardingCurrentReceiveFolder => 'Current Receive Folder';

  @override
  String get onboardingStatusPublicDownloads => 'Folder Ready';

  @override
  String get onboardingStatusAppFallback => 'Required';

  @override
  String get onboardingStorageAllow => 'Allow Public Downloads Access';

  @override
  String get onboardingStorageReady => 'Public Downloads Ready';

  @override
  String get onboardingChooseFolder => 'Choose Folder…';

  @override
  String get onboardingNetworkAndroidTitle => 'Local Network & Battery';

  @override
  String get onboardingNetworkDesktopTitle => 'Local Network Ready';

  @override
  String get onboardingNearbyWifiTitle => 'Nearby Wi-Fi & Local Discovery';

  @override
  String get onboardingNearbyWifiBody =>
      'Used strictly for discovering nearby devices, reading Wi-Fi band speed, and creating offline Direct QR hotspots — never for GPS tracking.';

  @override
  String get onboardingNearbyWifiAllow => 'Allow Nearby Wi-Fi';

  @override
  String get onboardingNearbyWifiEnabled => 'Nearby Wi-Fi Enabled';

  @override
  String get onboardingStatusRecommended => 'Recommended';

  @override
  String get onboardingBatteryTitle => 'Background & Battery (Optional)';

  @override
  String get onboardingStatusUnrestricted => 'Unrestricted';

  @override
  String get onboardingStatusStandard => 'Standard';

  @override
  String get onboardingOpenBatterySettings => 'Open Battery Settings';

  @override
  String get onboardingLanFirewallTitle => 'LAN Discovery & Firewall Ports';

  @override
  String onboardingLanFirewallSummary(String appName) {
    return '$appName discovers peers automatically over mDNS (UDP 5353) and LAN beacons (UDP 41318), and transfers over TCP 41330–41349.';
  }

  @override
  String get onboardingAllowWindowsFirewall => 'Allow Windows Firewall Rules';

  @override
  String get onboardingWindowsFirewallChecked => 'Windows Firewall Checked';

  @override
  String get onboardingLinuxFirewallIntro =>
      'If your distro runs UFW or firewalld, copy the rule below so peers can connect:';

  @override
  String get onboardingMacosLocalNetworkTip =>
      'When macOS prompts for Local Network access on first discovery, click Allow so nearby phones and computers appear automatically.';

  @override
  String copiedToolCommand(String toolName) {
    return 'Copied $toolName command';
  }

  @override
  String get settingsTitle => 'Settings & Diagnostics';

  @override
  String get settingsLanguageTitle => 'Language';

  @override
  String get settingsLanguageSystem => 'System Default';

  @override
  String get settingsLanguageEnglish => 'English';

  @override
  String get settingsLanguageHindi => 'हिन्दी (Hindi)';

  @override
  String get settingsSetupWizardTitle => 'Setup & Permissions Wizard';

  @override
  String get settingsSetupWizardSubtitle =>
      'Review notifications, receive folder, local network & battery tips';

  @override
  String get settingsPrivacyPolicyTitle => 'Privacy Policy';

  @override
  String get settingsShareAppLinkTitle => 'Share App Link';

  @override
  String get settingsOpenSourceLicensesTitle => 'Open-Source Licenses';

  @override
  String get settingsExportDiagnostics => 'Export Sanitized Diagnostics';

  @override
  String get settingsReportIssue => 'Report an Issue';

  @override
  String get nearbyTitle => 'Nearby Devices';

  @override
  String get trustedTitle => 'Trusted Devices';

  @override
  String get activityTitle => 'Transfers & Activity';

  @override
  String get sasVerifyTitle => 'Verify Security Code';

  @override
  String get sasConfirmMatch => 'Codes Match';

  @override
  String get sasReject => 'Reject';

  @override
  String get actionMoreActions => 'More actions';

  @override
  String get actionSend => 'Send';

  @override
  String get actionSendFolder => 'Send Folder';

  @override
  String get actionPairDevice => 'Pair Device';

  @override
  String get actionTestLinkSpeed => 'Test Link Speed';

  @override
  String get actionPasteClipboard => 'Paste Clipboard';

  @override
  String get actionQuickText => 'Quick Text';

  @override
  String get actionScanPairingQr => 'Scan Pairing QR';

  @override
  String get actionShowPairingQr => 'Show Pairing QR';

  @override
  String get actionConnectToIp => 'Connect to IP';

  @override
  String get actionBlock => 'Block';

  @override
  String get actionRefresh => 'Refresh';

  @override
  String get peerTrustedBadge => 'Trusted';

  @override
  String get peerNearbyLabel => 'Nearby device';

  @override
  String get transferCompleteTitle => 'Transfer complete';

  @override
  String get transferCancelledTitle => 'Transfer cancelled';

  @override
  String get transferFailedTitle => 'Transfer failed';

  @override
  String get transferConnectingTitle => 'Connecting…';

  @override
  String get transferHandshakingTitle => 'Securing connection…';

  @override
  String get transferVerifyingSasTitle => 'Verifying security code…';

  @override
  String get transferWaitingYourApproval => 'Waiting for your approval…';

  @override
  String get transferWaitingReceiver => 'Waiting for receiver…';

  @override
  String get transferPreparingFiles => 'Preparing files…';

  @override
  String get transferReconnectingTitle => 'Reconnecting…';

  @override
  String transferReconnectingAttempt(int attempt) {
    return 'Reconnecting (attempt #$attempt)…';
  }

  @override
  String get transferVerifyingIntegrity => 'Verifying integrity…';

  @override
  String get transferPausedTitle => 'Transfer paused';

  @override
  String get transferStreamingTitle => 'Transferring…';

  @override
  String get transferBadgeDone => 'Done';

  @override
  String get transferBadgeCancelled => 'Cancelled';

  @override
  String get transferBadgeFailed => 'Failed';

  @override
  String get transferPauseDisconnect => 'Pause / Disconnect';

  @override
  String get transferCancelDelete => 'Cancel & Delete';

  @override
  String get transferKeepTransferring => 'Keep Transferring';

  @override
  String get transferPauseKeepPartial => 'Pause & Keep Partial';

  @override
  String get transferCancelDeleteDialogTitle => 'Cancel & Delete Transfer?';

  @override
  String get transferPauseDialogTitle => 'Pause & Disconnect?';

  @override
  String get semanticsTransferProgressCard => 'Active transfer progress';

  @override
  String get sasReverifyTitle => 'Re-verify Changed Identity';

  @override
  String get sasVerifyConnectionTitle => 'Verify Connection Security';

  @override
  String get sasDoesNotMatchBlock => 'Doesn\'t Match (Block 10m)';

  @override
  String get sasTrustNewIdentity => 'Trust New Identity';

  @override
  String get sasCodesMatchVerify => 'Codes Match (Verify)';

  @override
  String get offerIfFileExists => 'If file exists:';

  @override
  String get tabHistory => 'History';

  @override
  String get tabReceived => 'Received';

  @override
  String get tabPartials => 'Partials';

  @override
  String get qrScanTitle => 'Scan Pairing QR';

  @override
  String get qrToggleFlashlight => 'Toggle Flashlight';

  @override
  String get qrSwitchCamera => 'Switch Camera';

  @override
  String get qrCameraPermissionRequired =>
      'Camera permission is required to scan pairing QR codes.';

  @override
  String qrCameraError(String code) {
    return 'Camera error: $code';
  }

  @override
  String get qrRetryCamera => 'Retry Camera';

  @override
  String get qrPointCameraHint =>
      'Point the camera at a PeerBolt pairing QR code';

  @override
  String get trustLevelTrusted => 'Trusted';

  @override
  String get trustLevelVerified => 'Verified';

  @override
  String get trustLevelBlocked => 'Blocked';

  @override
  String get trustLevelUnverified => 'Unverified';

  @override
  String get trustedEmptyTitle => 'No paired or trusted devices yet.';

  @override
  String get trustedEmptyBody =>
      'Pair with a QR code or SAS PIN once, then toggle Auto-Accept here for 1-tap transfers between your own devices.';

  @override
  String get trustedAutoAcceptBanner =>
      'Auto-Accept starts safe transfers up to each device\'s size limit without an Offer popup. Executables and scripts always ask first.';

  @override
  String trustedLastSeen(String time, String id) {
    return 'Last seen: $time • ID $id';
  }

  @override
  String get trustedUnblockAction => 'Unblock (Set as Verified)';

  @override
  String get trustedBlockAction => 'Block Device';

  @override
  String get trustedForgetAction => 'Forget Device';

  @override
  String get trustedDeviceLabel => 'Trusted Device';

  @override
  String get trustedDeviceSubtitle =>
      'Visible in Trusted Only mode & enables auto-accept rules';

  @override
  String get trustedAutoAcceptFilesTitle => 'Auto-accept files & folders';

  @override
  String get trustedAutoAcceptFilesSubtitle =>
      'Save safe files up to the size limit below without an Offer popup';

  @override
  String get trustedAutoAcceptMaxSize => 'Auto-accept max size';

  @override
  String get trustedUnlimited => 'Unlimited';

  @override
  String get trustedAutoAcceptClipboardTitle => 'Auto-accept clipboard drops';

  @override
  String get trustedAutoAcceptClipboardSubtitle =>
      'Accept text, links & screenshots into private staging';

  @override
  String get trustedAutoCopyClipboardTitle => 'Auto-copy received clipboard';

  @override
  String get trustedAutoCopyClipboardSubtitle =>
      'Copy received clipboard text to OS clipboard automatically';

  @override
  String get partialsFreeSpaceTitle => 'Free Allocated Space?';

  @override
  String partialsFreeSpaceBody(int count, String size) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other:
          'Delete all $count incomplete transfer files and reclaim $size on disk?\n\nThese transfers will start from 0% if sent again.',
      one:
          'Delete all 1 incomplete transfer file and reclaim $size on disk?\n\nThese transfers will start from 0% if sent again.',
    );
    return '$_temp0';
  }

  @override
  String partialsCleanAllWithSize(String size) {
    return 'Clean All ($size)';
  }

  @override
  String partialsFreedSpace(String size) {
    return 'Freed $size of allocated space';
  }

  @override
  String partialsReservedOnDisk(String size) {
    return '$size reserved on disk';
  }

  @override
  String get partialsNoReservedSpace => 'No reserved partial space';

  @override
  String partialsIncompleteCountHint(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other:
          '$count incomplete files — re-send to resume or clean to reclaim space.',
      one: '1 incomplete file — re-send to resume or clean to reclaim space.',
    );
    return '$_temp0';
  }

  @override
  String get partialsAllSpaceClean =>
      'All pre-allocated space is clean in this folder.';

  @override
  String get partialsCleanAll => 'Clean All';

  @override
  String get partialsScannedFolderLabel => 'Scanned Receive Folder';

  @override
  String get partialsBrowseFolder => 'Browse folder';

  @override
  String get partialsScanAction => 'Scan';

  @override
  String get partialsEmptyFolder =>
      'No incomplete (.pbpart) files found in this folder.';

  @override
  String partialsReceivedAllocated(
      String received, String percent, String allocated) {
    return '$received received ($percent%) · $allocated allocated';
  }

  @override
  String partialsSegmentsHint(int done, int total) {
    return 'Segments: $done / $total — re-send same file to resume';
  }

  @override
  String partialsDeleteAndFree(String size) {
    return 'Delete & free $size';
  }

  @override
  String partialsDeletedFreed(String fileName, String size) {
    return 'Deleted $fileName.pbpart — freed $size';
  }

  @override
  String get partialsScreenTitle => 'Incomplete & Storage';

  @override
  String get partialsRescanFolder => 'Rescan folder';

  @override
  String get settingsRenameDeviceTitle => 'Rename This Device';

  @override
  String get settingsDeviceNameLabel => 'Device Name';

  @override
  String get settingsDeviceNameHint => 'e.g. Work Laptop or My Phone';

  @override
  String get settingsEnableAllFilesFirst =>
      'Enable \"All files access\" first, then pick your receive folder again.';

  @override
  String get settingsNoFolderSelected =>
      'No folder selected (or provider unsupported). Pick a folder inside Internal Storage or Downloads.';

  @override
  String settingsCouldNotUseFolder(String error) {
    return 'Could not use folder: $error';
  }

  @override
  String settingsPrivacyPolicyDialogTitle(String appName) {
    return '$appName Privacy Policy';
  }

  @override
  String get privacySection1Title => '1. Offline-First & End-to-End Encrypted';

  @override
  String get privacySection1Body =>
      'Transfers happen directly over your local network using Noise XX/NNpsk0 encryption. No server ever sees your files, folders, clipboard items, or device keys.';

  @override
  String get privacySection2Title => '2. On-Device Data Only';

  @override
  String get privacySection2Body =>
      'Settings, trusted peer fingerprints, transfer history, and the 5 MB rolling sanitized log stay strictly on your device. Ephemeral clipboard drops auto-expire after 15 minutes.';

  @override
  String get privacySection3Title =>
      '3. Optional Zero-PII Anonymous Stats (Default OFF)';

  @override
  String get privacySection3Body =>
      'If you explicitly opt in, only coarse metrics (app version, OS, transport class, wire error code, size/speed bucket) are sent over HTTPS with IP headers stripped at the edge. No data is shared with third parties, and you can withdraw consent at any time in Settings.';

  @override
  String get settingsOpenWebPolicy => 'Open Web Policy';

  @override
  String get updateCheckDisabledTitle => 'Update Check Disabled';

  @override
  String get updateCheckDisabledBody =>
      'Update checks are disabled at compile time (DISABLE_UPDATE_CHECK=true). Please update through your system package manager or app store.';

  @override
  String updateLatestInstalled(String latest, String installed) {
    return 'Latest: v$latest  (Installed: v$installed)';
  }

  @override
  String updateMinRecommended(String version) {
    return 'Minimum recommended version is v$version. Updating is strongly advised.';
  }

  @override
  String get updateWhatsNew => 'What\'s New';

  @override
  String get updateDownloadAction => 'Download Update';

  @override
  String get updateUpToDateTitle => 'You\'re Up to Date';

  @override
  String updateUpToDateBody(String appName, String version) {
    return '$appName v$version is the latest available release.';
  }

  @override
  String get updateCheckUnavailableTitle => 'Update Check Unavailable';

  @override
  String updateCheckUnavailableBody(String url) {
    return 'Could not reach $url. PeerBolt works fully offline — try again when connected to the internet.';
  }

  @override
  String get diagnosticsModalTitle => 'Sanitized Diagnostics Export';

  @override
  String get diagnosticsSaveJson => 'Save JSON file';

  @override
  String diagnosticsSavedFile(String fileName) {
    return 'Saved $fileName';
  }

  @override
  String diagnosticsSaveFailed(String error) {
    return 'Could not save diagnostics: $error';
  }

  @override
  String get diagnosticsCopyTooltip => 'Copy to clipboard';

  @override
  String get diagnosticsCopied => 'Diagnostics copied to clipboard';

  @override
  String get diagnosticsReportGitHubTooltip => 'Report an issue on GitHub';

  @override
  String get diagnosticsModalDescription =>
      'Includes OS/app version, crypto backend, interface summary, firewall status, and up to 200 sanitized wire error codes. Usernames, file paths, and IP addresses are stripped.';

  @override
  String get settingsSectionDeviceStorage => 'Device & Storage';

  @override
  String get settingsRenameAction => 'Rename';

  @override
  String get settingsReceiveFolderTitle => 'Receive Folder';

  @override
  String get settingsChangeAction => 'Change';

  @override
  String get settingsResetDownloads => 'Reset to Default Downloads/PeerBolt';

  @override
  String get settingsAllFilesAccessTitle => 'All Files Access (Zero-Copy)';

  @override
  String get settingsAllFilesGranted =>
      'Granted — direct public Downloads & fast large-file sending';

  @override
  String get settingsAllFilesRequired =>
      'Required for public folder receiving and zero-copy sending';

  @override
  String get settingsGrantAction => 'Grant';

  @override
  String get settingsSectionConflictPolicy => 'File Conflict Policy';

  @override
  String get settingsConflictAutoRenameTitle => 'Auto-rename (recommended)';

  @override
  String get settingsConflictAutoRenameSubtitle =>
      'Saves duplicates as \"file (1).ext\" and merges folders safely';

  @override
  String get settingsConflictSkipTitle => 'Skip existing files';

  @override
  String get settingsConflictSkipSubtitle =>
      'Keeps existing files untouched and skips transferring duplicates';

  @override
  String get settingsConflictOverwriteTitle => 'Overwrite existing files';

  @override
  String get settingsConflictOverwriteSubtitle =>
      'Replaces existing files after verification; re-transfers completed files instead of skipping them on re-send';

  @override
  String get settingsConflictOverwriteWarning =>
      'Warning: Overwrite replaces existing files with matching names once the new file finishes verifying, and re-transfers already-completed files in a re-sent folder from scratch instead of skipping them.';

  @override
  String get settingsSectionSpeedUnits => 'Speed Display Units';

  @override
  String get settingsSectionLinkPrefs => 'Link Preferences';

  @override
  String get settingsLinkAllTitle => 'Use all available links (Aggressive LAN)';

  @override
  String get settingsLinkAllSubtitle =>
      'Races Thunderbolt, 2.5G/1G Ethernet, and Wi-Fi simultaneously';

  @override
  String get settingsLinkPreferWiredTitle => 'Prefer wired links';

  @override
  String get settingsLinkPreferWiredSubtitle =>
      'Prioritizes Thunderbolt and Ethernet over Wi-Fi';

  @override
  String get settingsLinkWiredOnlyTitle => 'Wired only';

  @override
  String get settingsLinkWiredOnlySubtitle =>
      'Disables transfers over wireless adapters';

  @override
  String get settingsSectionPrivacyLogging => 'Privacy & Logging';

  @override
  String get settingsTrayTitle => 'Keep Running in System Tray';

  @override
  String get settingsTrayUnavailable =>
      'AppIndicator tray is unavailable on this desktop (e.g., stock GNOME) — closing the window will exit normally.';

  @override
  String get settingsTraySubtitle =>
      'Closing the window hides PeerBolt to the system tray so nearby devices can keep sending files.';

  @override
  String get settingsLaunchAtLoginTitle => 'Launch at Login';

  @override
  String get settingsLaunchAtLoginSubtitle =>
      'Automatically start PeerBolt when you sign in to your desktop.';

  @override
  String get settingsAutoClearClipboardTitle =>
      'Auto-Clear Received Clipboard Text';

  @override
  String settingsAutoClearClipboardActive(int seconds) {
    return 'Clears auto-copied clipboard text after $seconds seconds if unchanged.';
  }

  @override
  String get settingsAutoClearClipboardInactive =>
      'Optional: automatically clear sensitive auto-copied clipboard text after a short delay.';

  @override
  String get settingsDimScreenTitle => 'Keep Screen Dimmed During Transfers';

  @override
  String get settingsDimScreenSubtitle =>
      'Dims screen brightness while awake to save battery and reduce heat on multi-GB transfers.';

  @override
  String get settingsUnredactedLogTitle => 'Unredacted Debug Logging';

  @override
  String get settingsUnredactedLogSubtitle =>
      'Includes exact file paths and IP addresses in peerbolt.log (5 MB rolling cap). Keep disabled for privacy.';

  @override
  String get settingsAnonymousStatsTitle => 'Anonymous Usage Stats (Optional)';

  @override
  String get settingsStatsCompiledOut =>
      'Disabled at compile time (DISABLE_TELEMETRY).';

  @override
  String get settingsStatsSubtitle =>
      'Default OFF. Sends only coarse version, OS, transport, error code, and size/speed buckets — zero filenames, IPs, or device IDs.';

  @override
  String settingsPrivacyPolicySubtitle(String domain) {
    return 'Offline-first P2P · Zero third-party sharing · $domain/privacy';
  }

  @override
  String settingsShareAppLinkSubtitle(String domain) {
    return 'Invite a nearby device · $domain/downloads';
  }

  @override
  String settingsLicensesSubtitle(String appName, String appVersion) {
    return '$appName $appVersion · Third-party attributions';
  }

  @override
  String get settingsAutoUpdateTitle => 'Automatic Update Checks';

  @override
  String get settingsAutoUpdateCompiledOut =>
      'Disabled at compile time (DISABLE_UPDATE_CHECK).';

  @override
  String get settingsAutoUpdateSubtitle =>
      'Checks static updates.json over HTTPS with zero device IDs; silent no-op offline.';

  @override
  String get settingsCheckUpdatesTitle => 'Check for Updates';

  @override
  String settingsCheckUpdatesManaged(String version) {
    return 'v$version · Managed by package distribution';
  }

  @override
  String settingsCheckUpdatesInstalled(String version, String domain) {
    return 'Installed: v$version · $domain/updates.json';
  }

  @override
  String get settingsIdentityKeyTitle => 'Identity Key Protection';

  @override
  String settingsKeyWrapActive(String backend) {
    return 'Hardware KeyWrap active ($backend)';
  }

  @override
  String get settingsKeyWrapFallback =>
      'Wrapped key file present (software fallback)';

  @override
  String get settingsKeyWrapSoftware =>
      'Software key storage (no OS hardware keystore on this platform)';

  @override
  String get settingsCryptoBackendTitle => 'Transport Crypto Backend';

  @override
  String get settingsLinuxFirewallTitle =>
      'Linux Firewall Rules (41330–41349/tcp, 41318 & 5353/udp)';

  @override
  String settingsCopyCommand(String tool) {
    return 'Copy $tool command';
  }

  @override
  String settingsCopiedCommand(String tool) {
    return 'Copied $tool command';
  }

  @override
  String shareAppDialogTitle(String appName) {
    return 'Share $appName';
  }

  @override
  String shareAppDialogBody(String appName) {
    return 'Scan this QR code on another phone or computer to download $appName.';
  }

  @override
  String get shareAppCopiedLink => 'Copied download link';

  @override
  String get mainDeviceNotSeenYet =>
      'Device not seen yet — tap a nearby device to send.';

  @override
  String mainSendingDirectly(String peerName, int session) {
    return 'Sending directly to $peerName (#$session)…';
  }

  @override
  String mainDirectShareFailed(String error) {
    return 'Direct share failed: $error';
  }

  @override
  String mainPairedAndTrusted(String peerName) {
    return 'Paired & trusted: $peerName';
  }

  @override
  String mainPreallocatedAcross(String size, int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$size is currently pre-allocated across $count incomplete files.',
      one: '$size is currently pre-allocated across 1 incomplete file.',
    );
    return '$_temp0';
  }

  @override
  String get mainInspectPartials => 'Inspect Partials';

  @override
  String get mainKeepForResume => 'Keep for Resume';

  @override
  String get mainKeepAnyway => 'Keep Anyway';

  @override
  String mainCleanedFreed(String size) {
    return 'Cleaned incomplete files — freed $size';
  }

  @override
  String mainCleanAndFree(String size) {
    return 'Clean & Free $size';
  }

  @override
  String get mainUpdateRequiredTitle => 'Update Required';

  @override
  String mainProtocolIncompatibleBody(String appVersion, String appName) {
    return 'This device (v$appVersion) and the other device are running incompatible protocol versions.\n\nUpdate $appName on the older device — or update both devices to the latest release — and try again.';
  }

  @override
  String get mainCheckThisDevice => 'Check This Device';

  @override
  String get mainOpenDownloads => 'Open Downloads';

  @override
  String mainInstalledLatest(String installed, String latest) {
    return 'Installed: v$installed  →  Latest: v$latest';
  }

  @override
  String sasIdentityChangedWarning(String peerName) {
    return 'WARNING: $peerName\'s cryptographic identity changed! Only confirm if you know this device was reinstalled or reset.';
  }

  @override
  String sasPeerLabel(String peerName) {
    return 'Peer: $peerName';
  }

  @override
  String get sasCompareCodeHint =>
      'Compare the security code on both screens to defeat network interception:';

  @override
  String sasSemanticsPin(String pin) {
    return 'Pairing security code: $pin';
  }

  @override
  String sasSemanticsWords(String words) {
    return 'High assurance security words: $words';
  }

  @override
  String sasKeyChangeAck(String peerName) {
    return 'I verified $peerName was reset/reinstalled and the codes match';
  }

  @override
  String get offerExecutableWarning =>
      'Warning: incoming transfer contains executable files or scripts. Exercise caution.';

  @override
  String offerFromSender(String senderName) {
    return 'From: $senderName';
  }

  @override
  String get offerTotalSizeLabel => 'Total Size:';

  @override
  String get offerEstimating => 'estimating…';

  @override
  String offerItemsList(String items) {
    return 'Items: $items';
  }

  @override
  String get offerPolicyAutoRename => 'Auto Rename (name (1))';

  @override
  String get offerPolicyOverwrite => 'Overwrite';

  @override
  String get offerPolicyOverwriteWarning =>
      'Existing files with the same name will be replaced after verification. Already-completed files in a re-sent folder will also be transferred again.';

  @override
  String get offerPolicySkip => 'Skip Existing';

  @override
  String get offerAllowStorageHint =>
      'Allow file access to save in Downloads/PeerBolt, then tap Accept again.';

  @override
  String get offerDeclineAndMute => 'Decline & Mute for this session';

  @override
  String offerMutedSender(String senderName) {
    return 'Muted offers from $senderName for this session';
  }

  @override
  String get actionUndo => 'Undo';

  @override
  String get quickTextCopyAction => 'Copy Text';

  @override
  String get quickTextCopied => 'Copied received text to clipboard';

  @override
  String get quickTextOpenLink => 'Open Link';

  @override
  String get quickTextOpenLinkFailed =>
      'Could not open link — copied to clipboard instead.';

  @override
  String clipboardMediaMeta(String senderName, String size) {
    return 'From $senderName • $size (ephemeral)';
  }

  @override
  String get clipboardMediaPreviewUnavailable =>
      'Preview unavailable — use Open or Save to Downloads.';

  @override
  String get clipboardMediaEphemeralNote =>
      'Staged ephemerally — save to Downloads to keep permanently.';

  @override
  String get clipboardMediaSaveToDownloads => 'Save to Downloads';

  @override
  String clipboardMediaSavedTo(String fileName) {
    return 'Saved to $fileName';
  }

  @override
  String clipboardMediaSaveFailed(String error) {
    return 'Could not save item: $error';
  }

  @override
  String activityExportRecordsTitle(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Export $count Transfer Records (JSON)',
      one: 'Export 1 Transfer Record (JSON)',
    );
    return '$_temp0';
  }

  @override
  String get activityAnonymizedTitle => 'Anonymized (Privacy-Safe)';

  @override
  String activityCopiedRecords(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Copied $count records as JSON.',
      one: 'Copied 1 record as JSON.',
    );
    return '$_temp0';
  }

  @override
  String activityCopiedAnonRecords(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Copied $count anonymized records as JSON.',
      one: 'Copied 1 anonymized record as JSON.',
    );
    return '$_temp0';
  }

  @override
  String activitySentTo(String peerName) {
    return 'Sent to $peerName';
  }

  @override
  String activityReceivedFrom(String peerName) {
    return 'Received from $peerName';
  }

  @override
  String get metricStatus => 'Status';

  @override
  String get metricSize => 'Size';

  @override
  String get metricDuration => 'Duration';

  @override
  String get metricAvgSpeed => 'Avg Speed';

  @override
  String get metricPeakSpeed => 'Peak Speed';

  @override
  String get metricFiles => 'Files';

  @override
  String get metricSymlinksSkipped => 'Symlinks Skipped';

  @override
  String get metricMethod => 'Method';

  @override
  String get metricLink => 'Link';

  @override
  String get metricActivePath => 'Active Path';

  @override
  String get metricStreams => 'Streams';

  @override
  String get metricRtt => 'RTT';

  @override
  String get metricBottleneck => 'Bottleneck';

  @override
  String get metricTcpRetrans => 'TCP Retrans';

  @override
  String get metricKernelRtt => 'Kernel RTT';

  @override
  String get metricWifi => 'Wi-Fi';

  @override
  String get metricSignal => 'Signal';

  @override
  String get metricPhyLink => 'PHY Link';

  @override
  String get metricCollision => 'Collision';

  @override
  String get metricPeakStreams => 'Peak Streams';

  @override
  String get metricCipher => 'Cipher';

  @override
  String get metricCryptoBackend => 'Crypto Backend';

  @override
  String get metricCompression => 'Compression';

  @override
  String get metricCompressionRaw => 'Raw';

  @override
  String get metricResumed => 'Resumed';

  @override
  String metricResumedReused(String size) {
    return '$size reused';
  }

  @override
  String get metricHashRetries => 'Hash Retries';

  @override
  String get metricPeerOs => 'Peer OS';

  @override
  String get metricPeerApp => 'Peer App';

  @override
  String get metricPlatform => 'Platform';

  @override
  String get activityThroughputTimeline => 'Throughput Timeline (1 Hz)';

  @override
  String activitySavedTo(String dir) {
    return 'Saved to: $dir';
  }

  @override
  String get activityItemsHeading => 'Items:';

  @override
  String get activityExportJson => 'Export JSON';

  @override
  String get activityOpenFolder => 'Open Folder';

  @override
  String get activityCancelSelection => 'Cancel selection';

  @override
  String activitySelectedCount(int count) {
    return '$count selected';
  }

  @override
  String activityCompletedTotal(int count, String size) {
    return '$count completed · $size total';
  }

  @override
  String activityRecordedTransfers(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count total recorded transfers',
      one: '1 total recorded transfer',
    );
    return '$_temp0';
  }

  @override
  String get activitySelectAction => 'Select';

  @override
  String get activityClearHistoryTitle => 'Clear Transfer History?';

  @override
  String get activityClearHistoryBody =>
      'This only clears the transfer log. Your received files on disk will not be deleted.';

  @override
  String get activityClearLog => 'Clear Log';

  @override
  String get activityClearAction => 'Clear';

  @override
  String get activityHistoryEmpty =>
      'No transfers recorded yet.\nCompleted, paused, and failed runs with speed metrics will appear here.';

  @override
  String activityToPeerTime(String peerName, String time) {
    return 'To $peerName · $time';
  }

  @override
  String activityFromPeerTime(String peerName, String time) {
    return 'From $peerName · $time';
  }

  @override
  String activityRowMetrics(
      String size, String avgSpeed, String peakSpeed, String duration) {
    return '$size · Avg $avgSpeed · Peak $peakSpeed · $duration';
  }

  @override
  String activitySkippedSymlinksSuffix(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: ' · $count symlinks skipped',
      one: ' · 1 symlink skipped',
    );
    return '$_temp0';
  }

  @override
  String get activityRemoveFromHistory => 'Remove from history';

  @override
  String get activityDeleteFileTitle => 'Delete File?';

  @override
  String activityDeleteFileBody(String fileName, String size) {
    return 'Permanently delete \"$fileName\" ($size) from disk?';
  }

  @override
  String get actionDelete => 'Delete';

  @override
  String activityDeleteFailed(String error) {
    return 'Delete failed: $error';
  }

  @override
  String activityIndexedGallery(int count) {
    return 'Indexed $count file(s) for Gallery';
  }

  @override
  String get activityRefreshFiles => 'Refresh files';

  @override
  String activityItemsWithSize(int count, String size) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count items · $size',
      one: '1 item · $size',
    );
    return '$_temp0';
  }

  @override
  String get activityScanGallery => 'Scan Gallery';

  @override
  String get activityReceivedEmpty =>
      'No received files found in this folder yet.';

  @override
  String get activityFolderLabel => 'Folder';

  @override
  String get activityNoAppToOpen => 'No app found to open this file.';

  @override
  String get activityDeleteFileTooltip => 'Delete file';

  @override
  String get nearbyPairDeviceTitle => 'Pair Device with QR or Code';

  @override
  String get nearbyPeerBoltQr => 'PeerBolt QR';

  @override
  String get nearbyWifiJoinQr => 'Wi-Fi Join QR';

  @override
  String nearbyHotspotBanner(String ssid, String band, String passphrase) {
    return 'Hotspot: $ssid · $band · Pass: $passphrase';
  }

  @override
  String get nearbyNoLocalAddressTitle =>
      'No Local Wi-Fi / LAN Address Detected';

  @override
  String get nearbyNoLocalAddressBody =>
      'Cellular and loopback (127.0.0.1) addresses cannot be used for local transfers. Join the same Wi-Fi or turn on a Hotspot, then tap Refresh.';

  @override
  String get nearbyRefreshNetwork => 'Refresh Network';

  @override
  String get nearbyCopyPairingCode => 'Copy pairing code';

  @override
  String nearbyCopiedPairingCode(String code) {
    return 'Copied pairing code $code';
  }

  @override
  String get nearbyFullIpCodeHint =>
      'Full-IP Code (works across campus/enterprise subnets)';

  @override
  String get nearbyCopyFullIpCode => 'Copy full-IP code';

  @override
  String nearbyCopiedFullIpCode(String code) {
    return 'Copied full-IP code $code';
  }

  @override
  String get nearbyWifiQrHint =>
      'That is a Wi-Fi network QR code — scan it with your phone\'s Camera app to join the Wi-Fi first.';

  @override
  String get nearbyUnrecognizedQr =>
      'Unrecognized QR code. Scan a PeerBolt pairing QR.';

  @override
  String get nearbyPairingQrScannedTitle => 'Pairing QR Scanned';

  @override
  String nearbyReadyToConnect(String target) {
    return 'Ready to connect to $target. Choose an action:';
  }

  @override
  String nearbyReachablePeer(String name, int rttMs, String addr) {
    return 'Reachable: $name • $rttMs ms ($addr)';
  }

  @override
  String get nearbyPeerFallback => 'Peer';

  @override
  String get nearbyPairOnly => 'Pair Only';

  @override
  String get nearbyFolderAction => 'Folder';

  @override
  String get nearbySendFilesAction => 'Send Files';

  @override
  String get nearbyConnectingForPairing => 'Connecting to peer for pairing...';

  @override
  String nearbyStartingPairingSession(int session) {
    return 'Starting pairing session #$session...';
  }

  @override
  String nearbyPairingFailed(String error) {
    return 'Pairing failed: $error';
  }

  @override
  String nearbySendingTextToPeer(String peerName, int session) {
    return 'Sending text to $peerName (session #$session)...';
  }

  @override
  String get nearbyQuickTextTitle => 'Quick Text / Clipboard Drop';

  @override
  String get nearbyPasteAction => 'Paste';

  @override
  String nearbyStagedFromClipboard(String summary) {
    return 'Staged from clipboard: $summary';
  }

  @override
  String get nearbyQuickTextHint =>
      'Paste a link, command, Wi-Fi note, or short message...';

  @override
  String get nearbyTapDeviceToSend =>
      'Tap a nearby device to send immediately:';

  @override
  String get nearbyConnectByCodeTitle => 'Connect by Code or IP';

  @override
  String get nearbyCodeOrIpLabel => '6-digit PIN, PB- code, or ip:port';

  @override
  String get nearbyCodeOrIpHint => '084-073 or 192.168.1.100:41330';

  @override
  String nearbyFixHint(String hint) {
    return 'Fix: $hint';
  }

  @override
  String nearbyLocalTargetSubnets(String localSubnets, String target) {
    return 'Local: $localSubnets  •  Target: $target';
  }

  @override
  String get nearbyTrustedOnlyDevice => 'Trusted-only device';

  @override
  String get nearbyReachablePeerFallback => 'Reachable peer';

  @override
  String get nearbyManualConnectTip =>
      'Tip: Open \"Show Pairing QR\" on the receiving device to see its 6-digit code.';

  @override
  String get nearbyPairAction => 'Pair';

  @override
  String nearbyStartingTransfer(int session) {
    return 'Starting transfer session #$session...';
  }

  @override
  String nearbyTransferInitFailed(String error) {
    return 'Failed to initiate transfer: $error';
  }

  @override
  String nearbyStartingFolderTransfer(int session) {
    return 'Starting folder transfer session #$session...';
  }

  @override
  String nearbyFolderTransferInitFailed(String error) {
    return 'Failed to initiate folder transfer: $error';
  }

  @override
  String get nearbyClipboardEmpty =>
      'Clipboard is empty (no files, image, or text found).';

  @override
  String get nearbyClipboardTooLarge =>
      'Clipboard text exceeds 1 MB Quick Text limit.';

  @override
  String nearbyReadyToShareClipboard(String summary) {
    return 'Ready to share from clipboard: $summary';
  }

  @override
  String nearbyTestingLinkTitle(String peerName) {
    return 'Testing Link to $peerName';
  }

  @override
  String get nearbyTestingLinkBody =>
      'Streaming 3 s encrypted memory-only burst (zero disk I/O)…';

  @override
  String nearbyLinkTestResultTitle(String peerName) {
    return 'Link Test: $peerName';
  }

  @override
  String nearbyLinkEndpoint(String addr) {
    return 'Endpoint: $addr';
  }

  @override
  String nearbyLinkRtt(String rtt) {
    return 'RTT: $rtt';
  }

  @override
  String nearbyLinkCipher(String cipher) {
    return 'Cipher: $cipher';
  }

  @override
  String nearbyLinkRetransmits(int count) {
    return 'TCP Retransmits: $count';
  }

  @override
  String nearbyLinkCwnd(int segs) {
    return 'Congestion Window: $segs segs';
  }

  @override
  String nearbyLinkTestFailed(String error) {
    return 'Link speed test failed: $error';
  }

  @override
  String get nearbyWinFirewallBody =>
      'Allow TCP 41330-41349 and UDP 41318/5353 on Private networks so nearby devices can discover and connect to this PC.';

  @override
  String get nearbyAllowPorts => 'Allow Ports';

  @override
  String get nearbyCopiedNetsh => 'Copied netsh firewall command to clipboard';

  @override
  String get nearbyCopyNetshCommand => 'Copy netsh Command';

  @override
  String get nearbyByCodeAction => 'By Code';

  @override
  String get nearbyClearStagedItems => 'Clear staged items';

  @override
  String get visibilityEveryone => 'Everyone';

  @override
  String get visibilityTrustedOnly => 'Trusted Only';

  @override
  String get visibilityOff => 'Off';

  @override
  String get nearbyHiddenBanner =>
      'Hidden from nearby devices — incoming transfers are blocked, but you can still send.';

  @override
  String nearbyMutedSendersCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count muted senders this session',
      one: '1 muted sender this session',
    );
    return '$_temp0';
  }

  @override
  String get nearbyUnmuteAll => 'Unmute All';

  @override
  String get nearbyLookingForDevices => 'Looking for nearby devices...';

  @override
  String get nearbyNotSeeingDeviceTitle => 'Not seeing your device?';

  @override
  String get nearbyNotSeeingDeviceTips =>
      '• Connect both devices to the same Wi-Fi, Ethernet, or a phone Hotspot.\n• Make sure Visibility is set to Everyone (or pair once for Trusted Only).\n• Campus / public Wi-Fi blocking discovery? Pair directly with QR or IP.';

  @override
  String get nearbyShowQrCode => 'Show QR / Code';

  @override
  String get nearbyScanQr => 'Scan QR';

  @override
  String nearbyLinuxFirewallBlocking(String tool) {
    return 'Linux firewall blocking discovery? ($tool)';
  }

  @override
  String get nearbyCopyFirewallCommand => 'Copy firewall command';

  @override
  String get nearbyFirewallCommandCopied =>
      'Firewall command copied to clipboard';

  @override
  String nearbyPairingWithPeer(String peerName, int session) {
    return 'Pairing with $peerName (session #$session)...';
  }

  @override
  String notifIncomingTitle(String sender) {
    return 'Incoming from $sender';
  }

  @override
  String get notifIncomingClipboardBody => 'Clipboard drop';

  @override
  String notifIncomingExecutableBody(String items, String size) {
    return 'Executable files · $items ($size) — review required';
  }

  @override
  String notifIncomingWithPolicyBody(String items, String size, String policy) {
    return '$items ($size) · $policy';
  }

  @override
  String notifSasTitle(String peer) {
    return 'Verify code with $peer';
  }

  @override
  String notifSasKeyChangedTitle(String peer) {
    return 'Security Alert: $peer key changed';
  }

  @override
  String get notifSasKeyChangedBody =>
      'Identity changed — tap Review to verify before trusting.';

  @override
  String notifSasBody(String digits) {
    return 'PIN: $digits';
  }

  @override
  String notifSasBodyWithWords(String digits, String words) {
    return 'PIN: $digits · $words';
  }

  @override
  String get notifActionMatch => 'Match';

  @override
  String get notifActionReject => 'Reject';

  @override
  String get notifActionCopy => 'Copy';

  @override
  String get notifActionOpenFile => 'Open File';

  @override
  String get notifActionOpenFolder => 'Open Folder';

  @override
  String get notifActionHistory => 'History';

  @override
  String get notifActionAutoAccept => 'Auto-Accept';

  @override
  String get notifActionInspectPartials => 'Partials';

  @override
  String notifCopiedFromTitle(String sender) {
    return 'Copied from $sender';
  }

  @override
  String notifClipboardFromTitle(String sender) {
    return 'Clipboard from $sender';
  }

  @override
  String notifClipboardImageTitle(String sender) {
    return 'Clipboard image from $sender';
  }

  @override
  String notifClipboardDropTitle(String sender) {
    return 'Clipboard drop from $sender';
  }

  @override
  String get notifDevicePairedTitle => 'Device paired';

  @override
  String notifDevicePairedBody(String peer) {
    return '$peer is now trusted.';
  }

  @override
  String notifReceivedFromTitle(String peer) {
    return 'Received from $peer';
  }

  @override
  String notifSentToTitle(String peer) {
    return 'Sent to $peer';
  }

  @override
  String get notifTransferFailedTitle => 'Transfer failed';

  @override
  String get notifTransferPausedTitle => 'Transfer paused';

  @override
  String notifTransferFailedBody(String peer, String reason) {
    return '$peer · $reason';
  }

  @override
  String transferSendingTo(String peer) {
    return 'Sending to $peer';
  }

  @override
  String transferReceivingFrom(String peer) {
    return 'Receiving from $peer';
  }

  @override
  String get transferCancelDeletedSnack =>
      'Transfer cancelled — partial files deleted.';

  @override
  String get transferPausedKeptSnack =>
      'Transfer paused — partial progress kept for resume.';

  @override
  String get transferCancelDeleteDialogBody =>
      'Stop this transfer immediately and delete any partial files to free allocated disk space. Progress cannot be resumed.';

  @override
  String get transferPauseDialogBody =>
      'Disconnect this transfer now and keep partial progress on disk so re-sending the same file resumes where it left off.';

  @override
  String get transferStatsCompleted => 'Completed';

  @override
  String get transferStatsCancelled => 'Cancelled';

  @override
  String get transferStatsFailed => 'Failed';

  @override
  String get transferStatsCalculating => 'calculating…';

  @override
  String transferStatsEtaRemaining(int mins, int secs) {
    return '${mins}m ${secs}s remaining';
  }

  @override
  String transferStatsSummary(String avg, String peak, String duration) {
    return 'Avg $avg · Peak $peak · $duration';
  }

  @override
  String transferFilesProgress(int done, int total) {
    String _temp0 = intl.Intl.pluralLogic(
      total,
      locale: localeName,
      other: 'files',
      one: 'file',
    );
    return '$done / $total $_temp0';
  }

  @override
  String transferFilesDoneOnly(int done) {
    String _temp0 = intl.Intl.pluralLogic(
      done,
      locale: localeName,
      other: '$done files',
      one: '1 file',
    );
    return '$_temp0';
  }

  @override
  String transferSymlinksSkipped(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count symlinks skipped',
      one: '1 symlink skipped',
    );
    return '$_temp0';
  }

  @override
  String get transferReviewOffer => 'Review Offer';

  @override
  String get bannerExecutableReviewRequired =>
      'Contains executables — review before accepting';

  @override
  String get trustedEditSizeLimit => 'Edit';

  @override
  String get trustedSizeLimitDialogTitle => 'Auto-Accept Max File Size';

  @override
  String get trustedSizeLimitUnlimitedToggle => 'Unlimited (no size cap)';

  @override
  String get trustedSizeLimitUnlimitedSubtitle =>
      'Auto-accept safe transfers of any size from this device';

  @override
  String get trustedSizeLimitValueLabel => 'Max size';

  @override
  String get trustedSizeLimitValueHint => 'e.g. 500 or 2.5';

  @override
  String get trustedSizeLimitInvalidError =>
      'Enter a number greater than 0 (max 10 TB)';

  @override
  String get trustedSizeLimitQuickPresets => 'Quick presets';

  @override
  String get settingsNotificationsTitle => 'Incoming Alerts & Notifications';

  @override
  String get settingsNotificationsGranted =>
      'Allowed — alerts for offers, pairing codes, and completed transfers';

  @override
  String get settingsNotificationsRequired =>
      'Required on Android 13+ for incoming file offers and progress alerts';

  @override
  String get clipboardImageCopyAction => 'Copy Image';

  @override
  String get clipboardImageCopiedSnack => 'Image copied to clipboard.';

  @override
  String get clipboardImageCopyFailed => 'Could not copy image to clipboard.';

  @override
  String get clipboardMediaSavedBadge => 'Saved';

  @override
  String get clipboardMediaSavedInDownloads => 'Saved in PeerBolt';

  @override
  String get clipboardImageTempCacheNote =>
      'Cached temporarily — tap Save to keep in PeerBolt.';

  @override
  String get clipboardFileAlreadyInDownloads => 'Saved directly in PeerBolt.';

  @override
  String clipboardMediaSavedCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count items',
      one: '1 item',
    );
    return 'Saved $_temp0 to PeerBolt';
  }

  @override
  String get clipboardMediaReceivedImage => 'Received Clipboard Image';

  @override
  String get clipboardMediaReceivedFiles => 'Received Clipboard Files';

  @override
  String get clipboardMediaReceivedFile => 'Received Clipboard File';

  @override
  String notifCopiedImageTitle(String sender) {
    return 'Copied image from $sender';
  }

  @override
  String get transferBadgeFinalizing => 'Saving…';

  @override
  String get metricNetworkSpeed => 'Network Speed';

  @override
  String get metricTransferSaving => 'Transfer / Saving';

  @override
  String get settingsDevicePeerIdTitle => 'Device Peer ID';

  @override
  String get settingsCopyPeerIdTooltip => 'Copy Device Peer ID';

  @override
  String settingsCopiedPeerId(String shortId) {
    return 'Copied Device Peer ID ($shortId)';
  }

  @override
  String get startupKeyringErrorTitle => 'Secure Keyring Required';

  @override
  String get startupEngineErrorTitle => 'Engine Startup Failed';

  @override
  String get startupKeyringHelpLinux =>
      'Unlock your desktop keyring (GNOME Keyring or KDE KWallet) and ensure org.freedesktop.secrets (libsecret-1) is available, then tap Retry.';

  @override
  String get startupKeyringHelpMacOS =>
      'Allow PeerBolt to access your macOS Keychain to unlock this device\'s identity key, then tap Retry.';

  @override
  String get startupKeyringHelpGeneric =>
      'Unlock your OS secure keystore so PeerBolt can protect this device\'s identity key without falling back to plaintext, then tap Retry.';

  @override
  String get startupRetryAction => 'Retry';

  @override
  String get startupKeyringMismatchHelp =>
      'This device\'s saved identity key no longer matches the OS secure keystore (for example after a reinstall, restore, or key reset). Tapping Retry won\'t recover it — tap Reset Device Identity to create a new key. Downloaded files, history, and settings stay intact, but paired devices will need to re-pair.';

  @override
  String get startupKeyringAuthHelp =>
      'Unlock your device with your PIN, password, pattern, or fingerprint, then tap Retry.';

  @override
  String get startupKeyringVersionHelp =>
      'This device\'s saved identity key uses a newer format than this app version supports. Update PeerBolt and tap Retry.';

  @override
  String get startupResetIdentityAction => 'Reset Device Identity';

  @override
  String get startupResetIdentityDialogTitle => 'Reset device identity?';

  @override
  String get startupResetIdentityDialogBody =>
      'PeerBolt will delete the unreadable identity key file and generate a new cryptographic identity. Your received files, transfer history, and settings will stay intact, but previously paired devices will ask you to re-verify or re-pair.';

  @override
  String get startupResetIdentityConfirm => 'Reset Identity';

  @override
  String get errTrustedOnlyTitle => 'Blocked by Trusted Only';

  @override
  String get errTrustedOnlyBody =>
      'The other device only accepts transfers from trusted devices. Switch it to Everyone or scan its QR code to pair first.';

  @override
  String get errHiddenTitle => 'Device Is Hidden';

  @override
  String get errHiddenBody =>
      'The other device\'s visibility is turned off. Switch it to Everyone or Trusted Only to connect.';

  @override
  String get errBlockedTitle => 'Device Blocked';

  @override
  String get errBlockedBody =>
      'Connections from this device are blocked. Unblock it in Trusted Devices if you want to connect.';

  @override
  String get errSasCancelledTitle => 'Verification Cancelled';

  @override
  String get errSasCancelledBody =>
      'The security code wasn\'t confirmed in time or was declined. Try again and confirm the 6-digit code on both screens.';

  @override
  String get errConnectionDeclinedTitle => 'Connection Declined';

  @override
  String get errConnectionDeclinedBody =>
      'The other device closed the connection before pairing finished. If it is set to Trusted Only or Hidden, switch it to Everyone or scan its QR code.';

  @override
  String get errQrInvalidTitle => 'QR Code Expired or Invalid';

  @override
  String get errQrInvalidBody =>
      'This pairing QR code has expired or was already used. Open Show Pairing QR on the other device for a fresh code.';

  @override
  String get errKeyChangedTitle => 'Device Identity Changed';

  @override
  String get errKeyChangedBody =>
      'This device\'s security key changed (for example, after reinstalling PeerBolt). Verify the security code again before trusting it.';

  @override
  String get errAuthFailedTitle => 'Security Check Failed';

  @override
  String get errAuthFailedBody =>
      'Could not verify the encrypted connection. Check that the other device allows connections and try pairing again.';

  @override
  String get errUnreachableTitle => 'Couldn\'t Reach Device';

  @override
  String get errUnreachableBody =>
      'Make sure PeerBolt is open on both devices, both are on the same Wi-Fi or cable, and no firewall or guest-Wi-Fi isolation is blocking the connection.';

  @override
  String get errConnectionDroppedTitle => 'Connection Interrupted';

  @override
  String get errConnectionDroppedBody =>
      'The network connection dropped before finishing. Keep both devices on the same network and send again — completed parts resume automatically.';

  @override
  String get errTimeoutTitle => 'Connection Timed Out';

  @override
  String get errTimeoutBody =>
      'The other device stopped responding. Check Wi-Fi signal or keep the screen awake, then retry.';

  @override
  String get errProtocolTitle => 'Unexpected Transfer Error';

  @override
  String get errProtocolBody =>
      'Received unexpected data from the other device. Make sure both devices are running the same version of PeerBolt and try again.';

  @override
  String get errUpdateRequiredTitle => 'Update Required';

  @override
  String get errUpdateRequiredBody =>
      'The other device uses an incompatible protocol version. Update the older app to connect.';

  @override
  String get errDeclinedTitle => 'Transfer Declined';

  @override
  String get errDeclinedBody =>
      'The other person declined the incoming transfer.';

  @override
  String get errBusyTitle => 'Device Is Busy';

  @override
  String get errBusyBody =>
      'The other device is handling another transfer right now. Wait a moment and try again.';

  @override
  String get errNoSpaceTitle => 'Not Enough Storage';

  @override
  String get errNoSpaceBody =>
      'The receiving drive doesn\'t have enough free space. Free up space or pick another folder in Settings.';

  @override
  String get errInvalidPathTitle => 'Unsupported File Name';

  @override
  String get errInvalidPathBody =>
      'A file name or folder path isn\'t allowed on the receiving device. Rename it and try again.';

  @override
  String get errLimitExceededTitle => 'Transfer Limit Exceeded';

  @override
  String get errLimitExceededBody =>
      'This transfer exceeded a safety size or folder-depth limit. Try sending fewer items at once.';

  @override
  String get errIntegrityFailedTitle => 'File Verification Failed';

  @override
  String get errIntegrityFailedBody =>
      'Part of the transfer didn\'t match its security checksum. Send the file again to re-verify it.';

  @override
  String get errStorageIoTitle => 'Storage Access Error';

  @override
  String get errStorageIoBody =>
      'Couldn\'t read or save files in the selected folder. Check folder permissions or choose a different download folder in Settings.';

  @override
  String get errCancelledTitle => 'Transfer Cancelled';

  @override
  String get errCancelledBody => 'The transfer was cancelled before finishing.';

  @override
  String get errSourceModifiedTitle => 'File Changed While Sending';

  @override
  String get errSourceModifiedBody =>
      'A file was modified or moved while being sent. Make sure it isn\'t being edited and send again.';

  @override
  String get errFsLimitTitle => 'Drive File-Size Limit';

  @override
  String get errFsLimitBody =>
      'A file exceeds the destination drive\'s limit (for example, 4 GB max on FAT32). Choose a different drive or folder.';

  @override
  String errUnknownWireTitle(String hex) {
    return 'Unsupported Error (0x$hex)';
  }

  @override
  String errUnknownWireBody(String hex) {
    return 'The other device reported a newer error code (0x$hex). Update the app if this keeps happening.';
  }

  @override
  String get errGenericTitle => 'Transfer Failed';

  @override
  String get errGenericBody =>
      'Something went wrong during the transfer. Check that both devices are connected and try again.';

  @override
  String get settingsAppearanceTitle => 'Appearance';

  @override
  String get settingsAppearanceSystem => 'System Default';

  @override
  String get settingsAppearanceLight => 'Light';

  @override
  String get settingsAppearanceDark => 'Dark';

  @override
  String get settingsAppearanceSubtitle =>
      'Choose a visual theme and surface style';

  @override
  String get themePresetSystem => 'System Auto';

  @override
  String get themePresetLight => 'Electric Day';

  @override
  String get themePresetDark => 'Midnight Slate';

  @override
  String get themePresetLiquidPrism => 'Liquid Prism';

  @override
  String get themePresetAuroraFrost => 'Aurora Frost';

  @override
  String get themePresetFrutigerAero => 'Frutiger Aero';

  @override
  String get themePresetHoloChrome => 'Holo Chrome';

  @override
  String get themePresetSynthwaveVolt => 'Synthwave Volt';

  @override
  String get themePresetBioAbyss => 'Bio Abyss';

  @override
  String get themePresetSunsetClay => 'Sunset Clay';

  @override
  String get themePresetPopBrutalist => 'Pop Brutalist';

  @override
  String get themePresetLavenderSoft => 'Lavender Soft';

  @override
  String get themeStyleAdaptive => 'Adaptive';

  @override
  String get themeStyleClean => 'Clean M3';

  @override
  String get themeStyleLiquidGlass => 'Liquid Glass';

  @override
  String get themeStyleGlassmorphism => 'Glassmorphism';

  @override
  String get themeStyleGlossyAqua => 'Glossy Aqua';

  @override
  String get themeStyleIridescent => 'Iridescent';

  @override
  String get themeStyleNeonBloom => 'Neon Bloom';

  @override
  String get themeStyleBioGlass => 'Bio Glass';

  @override
  String get themeStyleClaymorphism => 'Claymorphism';

  @override
  String get themeStyleNeoBrutalist => 'Neo-Brutalism';

  @override
  String get themeStyleNeumorphism => 'Neumorphism';
}
