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
      'Grant storage access so received files save directly to Downloads/StraightSend and appear immediately in Files & Gallery. If you skip this, files still save safely in app storage.';

  @override
  String get onboardingStorageDesktopBody =>
      'Incoming files are saved to the folder below. Keep the default or choose another folder now.';

  @override
  String get onboardingCurrentReceiveFolder => 'Current Receive Folder';

  @override
  String get onboardingStatusPublicDownloads => 'Public Downloads';

  @override
  String get onboardingStatusAppFallback => 'App Fallback';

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
}
