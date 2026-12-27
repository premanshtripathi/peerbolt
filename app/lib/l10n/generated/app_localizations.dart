import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_en.dart';
import 'app_localizations_hi.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'generated/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
      : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations)!;
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
    delegate,
    GlobalMaterialLocalizations.delegate,
    GlobalCupertinoLocalizations.delegate,
    GlobalWidgetsLocalizations.delegate,
  ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[
    Locale('en'),
    Locale('hi')
  ];

  /// No description provided for @navNearby.
  ///
  /// In en, this message translates to:
  /// **'Nearby'**
  String get navNearby;

  /// No description provided for @navTransfers.
  ///
  /// In en, this message translates to:
  /// **'Transfers'**
  String get navTransfers;

  /// No description provided for @navTrusted.
  ///
  /// In en, this message translates to:
  /// **'Trusted'**
  String get navTrusted;

  /// No description provided for @navSettings.
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get navSettings;

  /// No description provided for @actionCancel.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get actionCancel;

  /// No description provided for @actionSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get actionSave;

  /// No description provided for @actionClose.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get actionClose;

  /// No description provided for @actionNext.
  ///
  /// In en, this message translates to:
  /// **'Next'**
  String get actionNext;

  /// No description provided for @actionBack.
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get actionBack;

  /// No description provided for @actionSkipForNow.
  ///
  /// In en, this message translates to:
  /// **'Skip for now'**
  String get actionSkipForNow;

  /// No description provided for @actionStartSending.
  ///
  /// In en, this message translates to:
  /// **'Start Sending'**
  String get actionStartSending;

  /// No description provided for @actionAccept.
  ///
  /// In en, this message translates to:
  /// **'Accept'**
  String get actionAccept;

  /// No description provided for @actionDecline.
  ///
  /// In en, this message translates to:
  /// **'Decline'**
  String get actionDecline;

  /// No description provided for @actionUpdate.
  ///
  /// In en, this message translates to:
  /// **'Update'**
  String get actionUpdate;

  /// No description provided for @actionLater.
  ///
  /// In en, this message translates to:
  /// **'Later'**
  String get actionLater;

  /// No description provided for @actionReview.
  ///
  /// In en, this message translates to:
  /// **'Review'**
  String get actionReview;

  /// No description provided for @actionDismiss.
  ///
  /// In en, this message translates to:
  /// **'Dismiss'**
  String get actionDismiss;

  /// No description provided for @actionOk.
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get actionOk;

  /// No description provided for @actionCopyLink.
  ///
  /// In en, this message translates to:
  /// **'Copy Link'**
  String get actionCopyLink;

  /// No description provided for @actionOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get actionOpen;

  /// No description provided for @dragDropTitle.
  ///
  /// In en, this message translates to:
  /// **'Drop files or folders to share'**
  String get dragDropTitle;

  /// No description provided for @dragDropSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Release anywhere to stage and pick a nearby device'**
  String get dragDropSubtitle;

  /// No description provided for @statsPromptTitle.
  ///
  /// In en, this message translates to:
  /// **'Help Improve {appName} (Optional)'**
  String statsPromptTitle(String appName);

  /// No description provided for @statsPromptBody.
  ///
  /// In en, this message translates to:
  /// **'Offline-first P2P by default. Optional anonymous stats send only coarse metrics (app version, OS, transport type, error code, size/speed bucket) — never filenames, IPs, SSIDs, or device IDs.'**
  String get statsPromptBody;

  /// No description provided for @statsPromptNoThanks.
  ///
  /// In en, this message translates to:
  /// **'No Thanks'**
  String get statsPromptNoThanks;

  /// No description provided for @statsPromptEnable.
  ///
  /// In en, this message translates to:
  /// **'Enable Anonymous Stats'**
  String get statsPromptEnable;

  /// No description provided for @stalePartialsBanner.
  ///
  /// In en, this message translates to:
  /// **'{count} incomplete transfer(s) older than 7 days ({size})'**
  String stalePartialsBanner(int count, String size);

  /// No description provided for @incomingKindClipboard.
  ///
  /// In en, this message translates to:
  /// **'Clipboard'**
  String get incomingKindClipboard;

  /// No description provided for @incomingKindFiles.
  ///
  /// In en, this message translates to:
  /// **'Incoming'**
  String get incomingKindFiles;

  /// No description provided for @incomingFromSender.
  ///
  /// In en, this message translates to:
  /// **'{kind} from {senderName}'**
  String incomingFromSender(String kind, String senderName);

  /// No description provided for @itemsAndSize.
  ///
  /// In en, this message translates to:
  /// **'{count} item(s) · {size}'**
  String itemsAndSize(int count, String size);

  /// No description provided for @quickSetupTitle.
  ///
  /// In en, this message translates to:
  /// **'Quick Setup ({step}/{total})'**
  String quickSetupTitle(int step, int total);

  /// No description provided for @onboardingWelcomeTitle.
  ///
  /// In en, this message translates to:
  /// **'Welcome to {appName}'**
  String onboardingWelcomeTitle(String appName);

  /// No description provided for @onboardingWelcomeBody.
  ///
  /// In en, this message translates to:
  /// **'Fast, end-to-end encrypted local file sharing directly between your devices — no cloud, no accounts, no cables required.'**
  String get onboardingWelcomeBody;

  /// No description provided for @onboardingDeviceNameLabel.
  ///
  /// In en, this message translates to:
  /// **'This Device\'s Name'**
  String get onboardingDeviceNameLabel;

  /// No description provided for @onboardingDeviceNameHelper.
  ///
  /// In en, this message translates to:
  /// **'Shown to nearby devices on your local network'**
  String get onboardingDeviceNameHelper;

  /// No description provided for @onboardingCameraPrivacyNote.
  ///
  /// In en, this message translates to:
  /// **'Privacy first: Camera access is never requested up front — only when you tap Scan QR.'**
  String get onboardingCameraPrivacyNote;

  /// No description provided for @onboardingNotificationsTitle.
  ///
  /// In en, this message translates to:
  /// **'Notifications'**
  String get onboardingNotificationsTitle;

  /// No description provided for @onboardingNotificationsBody.
  ///
  /// In en, this message translates to:
  /// **'Allow notifications so you see incoming transfer requests, pairing verification codes, and live background transfer progress.'**
  String get onboardingNotificationsBody;

  /// No description provided for @onboardingNotificationsWhyTitle.
  ///
  /// In en, this message translates to:
  /// **'Why Android needs this'**
  String get onboardingNotificationsWhyTitle;

  /// No description provided for @onboardingNotificationsWhyBody.
  ///
  /// In en, this message translates to:
  /// **'• Accept or decline incoming transfers right from your notification shade.\n• Keeps large foreground transfers alive when switching apps or locking your screen.'**
  String get onboardingNotificationsWhyBody;

  /// No description provided for @onboardingNotificationsAllow.
  ///
  /// In en, this message translates to:
  /// **'Allow Notifications'**
  String get onboardingNotificationsAllow;

  /// No description provided for @onboardingNotificationsEnabled.
  ///
  /// In en, this message translates to:
  /// **'Notifications Enabled'**
  String get onboardingNotificationsEnabled;

  /// No description provided for @onboardingStatusAllowed.
  ///
  /// In en, this message translates to:
  /// **'Allowed'**
  String get onboardingStatusAllowed;

  /// No description provided for @onboardingStatusNotAllowed.
  ///
  /// In en, this message translates to:
  /// **'Not allowed'**
  String get onboardingStatusNotAllowed;

  /// No description provided for @onboardingStorageTitle.
  ///
  /// In en, this message translates to:
  /// **'Storage & Receive Folder'**
  String get onboardingStorageTitle;

  /// No description provided for @onboardingStorageAndroidBody.
  ///
  /// In en, this message translates to:
  /// **'Choose a receive folder so PeerBolt can save, overwrite, and list all files cleanly. Android blocks selecting Internal Storage root or the root Download folder — select a subfolder such as Download/PeerBolt (create it if needed).'**
  String get onboardingStorageAndroidBody;

  /// No description provided for @onboardingStorageDesktopBody.
  ///
  /// In en, this message translates to:
  /// **'Incoming files are saved to the folder below. Keep the default or choose another folder now.'**
  String get onboardingStorageDesktopBody;

  /// No description provided for @onboardingCurrentReceiveFolder.
  ///
  /// In en, this message translates to:
  /// **'Current Receive Folder'**
  String get onboardingCurrentReceiveFolder;

  /// No description provided for @onboardingStatusPublicDownloads.
  ///
  /// In en, this message translates to:
  /// **'Folder Ready'**
  String get onboardingStatusPublicDownloads;

  /// No description provided for @onboardingStatusAppFallback.
  ///
  /// In en, this message translates to:
  /// **'Required'**
  String get onboardingStatusAppFallback;

  /// No description provided for @onboardingStorageAllow.
  ///
  /// In en, this message translates to:
  /// **'Allow Public Downloads Access'**
  String get onboardingStorageAllow;

  /// No description provided for @onboardingStorageReady.
  ///
  /// In en, this message translates to:
  /// **'Public Downloads Ready'**
  String get onboardingStorageReady;

  /// No description provided for @onboardingChooseFolder.
  ///
  /// In en, this message translates to:
  /// **'Choose Folder…'**
  String get onboardingChooseFolder;

  /// No description provided for @onboardingNetworkAndroidTitle.
  ///
  /// In en, this message translates to:
  /// **'Local Network & Battery'**
  String get onboardingNetworkAndroidTitle;

  /// No description provided for @onboardingNetworkDesktopTitle.
  ///
  /// In en, this message translates to:
  /// **'Local Network Ready'**
  String get onboardingNetworkDesktopTitle;

  /// No description provided for @onboardingNearbyWifiTitle.
  ///
  /// In en, this message translates to:
  /// **'Nearby Wi-Fi & Local Discovery'**
  String get onboardingNearbyWifiTitle;

  /// No description provided for @onboardingNearbyWifiBody.
  ///
  /// In en, this message translates to:
  /// **'Used strictly for discovering nearby devices, reading Wi-Fi band speed, and creating offline Direct QR hotspots — never for GPS tracking.'**
  String get onboardingNearbyWifiBody;

  /// No description provided for @onboardingNearbyWifiAllow.
  ///
  /// In en, this message translates to:
  /// **'Allow Nearby Wi-Fi'**
  String get onboardingNearbyWifiAllow;

  /// No description provided for @onboardingNearbyWifiEnabled.
  ///
  /// In en, this message translates to:
  /// **'Nearby Wi-Fi Enabled'**
  String get onboardingNearbyWifiEnabled;

  /// No description provided for @onboardingStatusRecommended.
  ///
  /// In en, this message translates to:
  /// **'Recommended'**
  String get onboardingStatusRecommended;

  /// No description provided for @onboardingBatteryTitle.
  ///
  /// In en, this message translates to:
  /// **'Background & Battery (Optional)'**
  String get onboardingBatteryTitle;

  /// No description provided for @onboardingStatusUnrestricted.
  ///
  /// In en, this message translates to:
  /// **'Unrestricted'**
  String get onboardingStatusUnrestricted;

  /// No description provided for @onboardingStatusStandard.
  ///
  /// In en, this message translates to:
  /// **'Standard'**
  String get onboardingStatusStandard;

  /// No description provided for @onboardingOpenBatterySettings.
  ///
  /// In en, this message translates to:
  /// **'Open Battery Settings'**
  String get onboardingOpenBatterySettings;

  /// No description provided for @onboardingLanFirewallTitle.
  ///
  /// In en, this message translates to:
  /// **'LAN Discovery & Firewall Ports'**
  String get onboardingLanFirewallTitle;

  /// No description provided for @onboardingLanFirewallSummary.
  ///
  /// In en, this message translates to:
  /// **'{appName} discovers peers automatically over mDNS (UDP 5353) and LAN beacons (UDP 41318), and transfers over TCP 41330–41349.'**
  String onboardingLanFirewallSummary(String appName);

  /// No description provided for @onboardingAllowWindowsFirewall.
  ///
  /// In en, this message translates to:
  /// **'Allow Windows Firewall Rules'**
  String get onboardingAllowWindowsFirewall;

  /// No description provided for @onboardingWindowsFirewallChecked.
  ///
  /// In en, this message translates to:
  /// **'Windows Firewall Checked'**
  String get onboardingWindowsFirewallChecked;

  /// No description provided for @onboardingLinuxFirewallIntro.
  ///
  /// In en, this message translates to:
  /// **'If your distro runs UFW or firewalld, copy the rule below so peers can connect:'**
  String get onboardingLinuxFirewallIntro;

  /// No description provided for @onboardingMacosLocalNetworkTip.
  ///
  /// In en, this message translates to:
  /// **'When macOS prompts for Local Network access on first discovery, click Allow so nearby phones and computers appear automatically.'**
  String get onboardingMacosLocalNetworkTip;

  /// No description provided for @copiedToolCommand.
  ///
  /// In en, this message translates to:
  /// **'Copied {toolName} command'**
  String copiedToolCommand(String toolName);

  /// No description provided for @settingsTitle.
  ///
  /// In en, this message translates to:
  /// **'Settings & Diagnostics'**
  String get settingsTitle;

  /// No description provided for @settingsLanguageTitle.
  ///
  /// In en, this message translates to:
  /// **'Language'**
  String get settingsLanguageTitle;

  /// No description provided for @settingsLanguageSystem.
  ///
  /// In en, this message translates to:
  /// **'System Default'**
  String get settingsLanguageSystem;

  /// No description provided for @settingsLanguageEnglish.
  ///
  /// In en, this message translates to:
  /// **'English'**
  String get settingsLanguageEnglish;

  /// No description provided for @settingsLanguageHindi.
  ///
  /// In en, this message translates to:
  /// **'हिन्दी (Hindi)'**
  String get settingsLanguageHindi;

  /// No description provided for @settingsSetupWizardTitle.
  ///
  /// In en, this message translates to:
  /// **'Setup & Permissions Wizard'**
  String get settingsSetupWizardTitle;

  /// No description provided for @settingsSetupWizardSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Review notifications, receive folder, local network & battery tips'**
  String get settingsSetupWizardSubtitle;

  /// No description provided for @settingsPrivacyPolicyTitle.
  ///
  /// In en, this message translates to:
  /// **'Privacy Policy'**
  String get settingsPrivacyPolicyTitle;

  /// No description provided for @settingsShareAppLinkTitle.
  ///
  /// In en, this message translates to:
  /// **'Share App Link'**
  String get settingsShareAppLinkTitle;

  /// No description provided for @settingsOpenSourceLicensesTitle.
  ///
  /// In en, this message translates to:
  /// **'Open-Source Licenses'**
  String get settingsOpenSourceLicensesTitle;

  /// No description provided for @settingsExportDiagnostics.
  ///
  /// In en, this message translates to:
  /// **'Export Sanitized Diagnostics'**
  String get settingsExportDiagnostics;

  /// No description provided for @settingsReportIssue.
  ///
  /// In en, this message translates to:
  /// **'Report an Issue'**
  String get settingsReportIssue;

  /// No description provided for @nearbyTitle.
  ///
  /// In en, this message translates to:
  /// **'Nearby Devices'**
  String get nearbyTitle;

  /// No description provided for @trustedTitle.
  ///
  /// In en, this message translates to:
  /// **'Trusted Devices'**
  String get trustedTitle;

  /// No description provided for @activityTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfers & Activity'**
  String get activityTitle;

  /// No description provided for @sasVerifyTitle.
  ///
  /// In en, this message translates to:
  /// **'Verify Security Code'**
  String get sasVerifyTitle;

  /// No description provided for @sasConfirmMatch.
  ///
  /// In en, this message translates to:
  /// **'Codes Match'**
  String get sasConfirmMatch;

  /// No description provided for @sasReject.
  ///
  /// In en, this message translates to:
  /// **'Reject'**
  String get sasReject;

  /// No description provided for @actionMoreActions.
  ///
  /// In en, this message translates to:
  /// **'More actions'**
  String get actionMoreActions;

  /// No description provided for @actionSend.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get actionSend;

  /// No description provided for @actionSendFolder.
  ///
  /// In en, this message translates to:
  /// **'Send Folder'**
  String get actionSendFolder;

  /// No description provided for @actionPairDevice.
  ///
  /// In en, this message translates to:
  /// **'Pair Device'**
  String get actionPairDevice;

  /// No description provided for @actionTestLinkSpeed.
  ///
  /// In en, this message translates to:
  /// **'Test Link Speed'**
  String get actionTestLinkSpeed;

  /// No description provided for @actionPasteClipboard.
  ///
  /// In en, this message translates to:
  /// **'Paste Clipboard'**
  String get actionPasteClipboard;

  /// No description provided for @actionQuickText.
  ///
  /// In en, this message translates to:
  /// **'Quick Text'**
  String get actionQuickText;

  /// No description provided for @actionScanPairingQr.
  ///
  /// In en, this message translates to:
  /// **'Scan Pairing QR'**
  String get actionScanPairingQr;

  /// No description provided for @actionShowPairingQr.
  ///
  /// In en, this message translates to:
  /// **'Show Pairing QR'**
  String get actionShowPairingQr;

  /// No description provided for @actionConnectToIp.
  ///
  /// In en, this message translates to:
  /// **'Connect to IP'**
  String get actionConnectToIp;

  /// No description provided for @actionBlock.
  ///
  /// In en, this message translates to:
  /// **'Block'**
  String get actionBlock;

  /// No description provided for @actionRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get actionRefresh;

  /// No description provided for @peerTrustedBadge.
  ///
  /// In en, this message translates to:
  /// **'Trusted'**
  String get peerTrustedBadge;

  /// No description provided for @peerNearbyLabel.
  ///
  /// In en, this message translates to:
  /// **'Nearby device'**
  String get peerNearbyLabel;

  /// No description provided for @transferCompleteTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer complete'**
  String get transferCompleteTitle;

  /// No description provided for @transferCancelledTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer cancelled'**
  String get transferCancelledTitle;

  /// No description provided for @transferFailedTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer failed'**
  String get transferFailedTitle;

  /// No description provided for @transferConnectingTitle.
  ///
  /// In en, this message translates to:
  /// **'Connecting…'**
  String get transferConnectingTitle;

  /// No description provided for @transferHandshakingTitle.
  ///
  /// In en, this message translates to:
  /// **'Securing connection…'**
  String get transferHandshakingTitle;

  /// No description provided for @transferVerifyingSasTitle.
  ///
  /// In en, this message translates to:
  /// **'Verifying security code…'**
  String get transferVerifyingSasTitle;

  /// No description provided for @transferWaitingYourApproval.
  ///
  /// In en, this message translates to:
  /// **'Waiting for your approval…'**
  String get transferWaitingYourApproval;

  /// No description provided for @transferWaitingReceiver.
  ///
  /// In en, this message translates to:
  /// **'Waiting for receiver…'**
  String get transferWaitingReceiver;

  /// No description provided for @transferPreparingFiles.
  ///
  /// In en, this message translates to:
  /// **'Preparing files…'**
  String get transferPreparingFiles;

  /// No description provided for @transferReconnectingTitle.
  ///
  /// In en, this message translates to:
  /// **'Reconnecting…'**
  String get transferReconnectingTitle;

  /// No description provided for @transferReconnectingAttempt.
  ///
  /// In en, this message translates to:
  /// **'Reconnecting (attempt #{attempt})…'**
  String transferReconnectingAttempt(int attempt);

  /// No description provided for @transferVerifyingIntegrity.
  ///
  /// In en, this message translates to:
  /// **'Verifying integrity…'**
  String get transferVerifyingIntegrity;

  /// No description provided for @transferPausedTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer paused'**
  String get transferPausedTitle;

  /// No description provided for @transferStreamingTitle.
  ///
  /// In en, this message translates to:
  /// **'Transferring…'**
  String get transferStreamingTitle;

  /// No description provided for @transferBadgeDone.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get transferBadgeDone;

  /// No description provided for @transferBadgeCancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get transferBadgeCancelled;

  /// No description provided for @transferBadgeFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed'**
  String get transferBadgeFailed;

  /// No description provided for @transferPauseDisconnect.
  ///
  /// In en, this message translates to:
  /// **'Pause / Disconnect'**
  String get transferPauseDisconnect;

  /// No description provided for @transferCancelDelete.
  ///
  /// In en, this message translates to:
  /// **'Cancel & Delete'**
  String get transferCancelDelete;

  /// No description provided for @transferKeepTransferring.
  ///
  /// In en, this message translates to:
  /// **'Keep Transferring'**
  String get transferKeepTransferring;

  /// No description provided for @transferPauseKeepPartial.
  ///
  /// In en, this message translates to:
  /// **'Pause & Keep Partial'**
  String get transferPauseKeepPartial;

  /// No description provided for @transferCancelDeleteDialogTitle.
  ///
  /// In en, this message translates to:
  /// **'Cancel & Delete Transfer?'**
  String get transferCancelDeleteDialogTitle;

  /// No description provided for @transferPauseDialogTitle.
  ///
  /// In en, this message translates to:
  /// **'Pause & Disconnect?'**
  String get transferPauseDialogTitle;

  /// No description provided for @semanticsTransferProgressCard.
  ///
  /// In en, this message translates to:
  /// **'Active transfer progress'**
  String get semanticsTransferProgressCard;

  /// No description provided for @sasReverifyTitle.
  ///
  /// In en, this message translates to:
  /// **'Re-verify Changed Identity'**
  String get sasReverifyTitle;

  /// No description provided for @sasVerifyConnectionTitle.
  ///
  /// In en, this message translates to:
  /// **'Verify Connection Security'**
  String get sasVerifyConnectionTitle;

  /// No description provided for @sasDoesNotMatchBlock.
  ///
  /// In en, this message translates to:
  /// **'Doesn\'t Match (Block 10m)'**
  String get sasDoesNotMatchBlock;

  /// No description provided for @sasTrustNewIdentity.
  ///
  /// In en, this message translates to:
  /// **'Trust New Identity'**
  String get sasTrustNewIdentity;

  /// No description provided for @sasCodesMatchVerify.
  ///
  /// In en, this message translates to:
  /// **'Codes Match (Verify)'**
  String get sasCodesMatchVerify;

  /// No description provided for @offerIfFileExists.
  ///
  /// In en, this message translates to:
  /// **'If file exists:'**
  String get offerIfFileExists;

  /// No description provided for @tabHistory.
  ///
  /// In en, this message translates to:
  /// **'History'**
  String get tabHistory;

  /// No description provided for @tabReceived.
  ///
  /// In en, this message translates to:
  /// **'Received'**
  String get tabReceived;

  /// No description provided for @tabPartials.
  ///
  /// In en, this message translates to:
  /// **'Partials'**
  String get tabPartials;

  /// No description provided for @qrScanTitle.
  ///
  /// In en, this message translates to:
  /// **'Scan Pairing QR'**
  String get qrScanTitle;

  /// No description provided for @qrToggleFlashlight.
  ///
  /// In en, this message translates to:
  /// **'Toggle Flashlight'**
  String get qrToggleFlashlight;

  /// No description provided for @qrSwitchCamera.
  ///
  /// In en, this message translates to:
  /// **'Switch Camera'**
  String get qrSwitchCamera;

  /// No description provided for @qrCameraPermissionRequired.
  ///
  /// In en, this message translates to:
  /// **'Camera permission is required to scan pairing QR codes.'**
  String get qrCameraPermissionRequired;

  /// No description provided for @qrCameraError.
  ///
  /// In en, this message translates to:
  /// **'Camera error: {code}'**
  String qrCameraError(String code);

  /// No description provided for @qrRetryCamera.
  ///
  /// In en, this message translates to:
  /// **'Retry Camera'**
  String get qrRetryCamera;

  /// No description provided for @qrPointCameraHint.
  ///
  /// In en, this message translates to:
  /// **'Point the camera at a PeerBolt pairing QR code'**
  String get qrPointCameraHint;

  /// No description provided for @trustLevelTrusted.
  ///
  /// In en, this message translates to:
  /// **'Trusted'**
  String get trustLevelTrusted;

  /// No description provided for @trustLevelVerified.
  ///
  /// In en, this message translates to:
  /// **'Verified'**
  String get trustLevelVerified;

  /// No description provided for @trustLevelBlocked.
  ///
  /// In en, this message translates to:
  /// **'Blocked'**
  String get trustLevelBlocked;

  /// No description provided for @trustLevelUnverified.
  ///
  /// In en, this message translates to:
  /// **'Unverified'**
  String get trustLevelUnverified;

  /// No description provided for @trustedEmptyTitle.
  ///
  /// In en, this message translates to:
  /// **'No paired or trusted devices yet.'**
  String get trustedEmptyTitle;

  /// No description provided for @trustedEmptyBody.
  ///
  /// In en, this message translates to:
  /// **'Pair with a QR code or SAS PIN once, then toggle Auto-Accept here for 1-tap transfers between your own devices.'**
  String get trustedEmptyBody;

  /// No description provided for @trustedAutoAcceptBanner.
  ///
  /// In en, this message translates to:
  /// **'Auto-Accept starts safe transfers up to each device\'s size limit without an Offer popup. Executables and scripts always ask first.'**
  String get trustedAutoAcceptBanner;

  /// No description provided for @trustedLastSeen.
  ///
  /// In en, this message translates to:
  /// **'Last seen: {time} • ID {id}'**
  String trustedLastSeen(String time, String id);

  /// No description provided for @trustedUnblockAction.
  ///
  /// In en, this message translates to:
  /// **'Unblock (Set as Verified)'**
  String get trustedUnblockAction;

  /// No description provided for @trustedBlockAction.
  ///
  /// In en, this message translates to:
  /// **'Block Device'**
  String get trustedBlockAction;

  /// No description provided for @trustedForgetAction.
  ///
  /// In en, this message translates to:
  /// **'Forget Device'**
  String get trustedForgetAction;

  /// No description provided for @trustedDeviceLabel.
  ///
  /// In en, this message translates to:
  /// **'Trusted Device'**
  String get trustedDeviceLabel;

  /// No description provided for @trustedDeviceSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Visible in Trusted Only mode & enables auto-accept rules'**
  String get trustedDeviceSubtitle;

  /// No description provided for @trustedAutoAcceptFilesTitle.
  ///
  /// In en, this message translates to:
  /// **'Auto-accept files & folders'**
  String get trustedAutoAcceptFilesTitle;

  /// No description provided for @trustedAutoAcceptFilesSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Save safe files up to the size limit below without an Offer popup'**
  String get trustedAutoAcceptFilesSubtitle;

  /// No description provided for @trustedAutoAcceptMaxSize.
  ///
  /// In en, this message translates to:
  /// **'Auto-accept max size'**
  String get trustedAutoAcceptMaxSize;

  /// No description provided for @trustedUnlimited.
  ///
  /// In en, this message translates to:
  /// **'Unlimited'**
  String get trustedUnlimited;

  /// No description provided for @trustedAutoAcceptClipboardTitle.
  ///
  /// In en, this message translates to:
  /// **'Auto-accept clipboard drops'**
  String get trustedAutoAcceptClipboardTitle;

  /// No description provided for @trustedAutoAcceptClipboardSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Accept text, links & screenshots into private staging'**
  String get trustedAutoAcceptClipboardSubtitle;

  /// No description provided for @trustedAutoCopyClipboardTitle.
  ///
  /// In en, this message translates to:
  /// **'Auto-copy received clipboard'**
  String get trustedAutoCopyClipboardTitle;

  /// No description provided for @trustedAutoCopyClipboardSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Copy received clipboard text to OS clipboard automatically'**
  String get trustedAutoCopyClipboardSubtitle;

  /// No description provided for @partialsFreeSpaceTitle.
  ///
  /// In en, this message translates to:
  /// **'Free Allocated Space?'**
  String get partialsFreeSpaceTitle;

  /// No description provided for @partialsFreeSpaceBody.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Delete all 1 incomplete transfer file and reclaim {size} on disk?\n\nThese transfers will start from 0% if sent again.} other{Delete all {count} incomplete transfer files and reclaim {size} on disk?\n\nThese transfers will start from 0% if sent again.}}'**
  String partialsFreeSpaceBody(int count, String size);

  /// No description provided for @partialsCleanAllWithSize.
  ///
  /// In en, this message translates to:
  /// **'Clean All ({size})'**
  String partialsCleanAllWithSize(String size);

  /// No description provided for @partialsFreedSpace.
  ///
  /// In en, this message translates to:
  /// **'Freed {size} of allocated space'**
  String partialsFreedSpace(String size);

  /// No description provided for @partialsReservedOnDisk.
  ///
  /// In en, this message translates to:
  /// **'{size} reserved on disk'**
  String partialsReservedOnDisk(String size);

  /// No description provided for @partialsNoReservedSpace.
  ///
  /// In en, this message translates to:
  /// **'No reserved partial space'**
  String get partialsNoReservedSpace;

  /// No description provided for @partialsIncompleteCountHint.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 incomplete file — re-send to resume or clean to reclaim space.} other{{count} incomplete files — re-send to resume or clean to reclaim space.}}'**
  String partialsIncompleteCountHint(int count);

  /// No description provided for @partialsAllSpaceClean.
  ///
  /// In en, this message translates to:
  /// **'All pre-allocated space is clean in this folder.'**
  String get partialsAllSpaceClean;

  /// No description provided for @partialsCleanAll.
  ///
  /// In en, this message translates to:
  /// **'Clean All'**
  String get partialsCleanAll;

  /// No description provided for @partialsScannedFolderLabel.
  ///
  /// In en, this message translates to:
  /// **'Scanned Receive Folder'**
  String get partialsScannedFolderLabel;

  /// No description provided for @partialsBrowseFolder.
  ///
  /// In en, this message translates to:
  /// **'Browse folder'**
  String get partialsBrowseFolder;

  /// No description provided for @partialsScanAction.
  ///
  /// In en, this message translates to:
  /// **'Scan'**
  String get partialsScanAction;

  /// No description provided for @partialsEmptyFolder.
  ///
  /// In en, this message translates to:
  /// **'No incomplete (.pbpart) files found in this folder.'**
  String get partialsEmptyFolder;

  /// No description provided for @partialsReceivedAllocated.
  ///
  /// In en, this message translates to:
  /// **'{received} received ({percent}%) · {allocated} allocated'**
  String partialsReceivedAllocated(
      String received, String percent, String allocated);

  /// No description provided for @partialsSegmentsHint.
  ///
  /// In en, this message translates to:
  /// **'Segments: {done} / {total} — re-send same file to resume'**
  String partialsSegmentsHint(int done, int total);

  /// No description provided for @partialsDeleteAndFree.
  ///
  /// In en, this message translates to:
  /// **'Delete & free {size}'**
  String partialsDeleteAndFree(String size);

  /// No description provided for @partialsDeletedFreed.
  ///
  /// In en, this message translates to:
  /// **'Deleted {fileName}.pbpart — freed {size}'**
  String partialsDeletedFreed(String fileName, String size);

  /// No description provided for @partialsScreenTitle.
  ///
  /// In en, this message translates to:
  /// **'Incomplete & Storage'**
  String get partialsScreenTitle;

  /// No description provided for @partialsRescanFolder.
  ///
  /// In en, this message translates to:
  /// **'Rescan folder'**
  String get partialsRescanFolder;

  /// No description provided for @settingsRenameDeviceTitle.
  ///
  /// In en, this message translates to:
  /// **'Rename This Device'**
  String get settingsRenameDeviceTitle;

  /// No description provided for @settingsDeviceNameLabel.
  ///
  /// In en, this message translates to:
  /// **'Device Name'**
  String get settingsDeviceNameLabel;

  /// No description provided for @settingsDeviceNameHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Work Laptop or My Phone'**
  String get settingsDeviceNameHint;

  /// No description provided for @settingsEnableAllFilesFirst.
  ///
  /// In en, this message translates to:
  /// **'Enable \"All files access\" first, then pick your receive folder again.'**
  String get settingsEnableAllFilesFirst;

  /// No description provided for @settingsNoFolderSelected.
  ///
  /// In en, this message translates to:
  /// **'No folder selected (or provider unsupported). Pick a folder inside Internal Storage or Downloads.'**
  String get settingsNoFolderSelected;

  /// No description provided for @settingsCouldNotUseFolder.
  ///
  /// In en, this message translates to:
  /// **'Could not use folder: {error}'**
  String settingsCouldNotUseFolder(String error);

  /// No description provided for @settingsPrivacyPolicyDialogTitle.
  ///
  /// In en, this message translates to:
  /// **'{appName} Privacy Policy'**
  String settingsPrivacyPolicyDialogTitle(String appName);

  /// No description provided for @privacySection1Title.
  ///
  /// In en, this message translates to:
  /// **'1. Offline-First & End-to-End Encrypted'**
  String get privacySection1Title;

  /// No description provided for @privacySection1Body.
  ///
  /// In en, this message translates to:
  /// **'Transfers happen directly over your local network using Noise XX/NNpsk0 encryption. No server ever sees your files, folders, clipboard items, or device keys.'**
  String get privacySection1Body;

  /// No description provided for @privacySection2Title.
  ///
  /// In en, this message translates to:
  /// **'2. On-Device Data Only'**
  String get privacySection2Title;

  /// No description provided for @privacySection2Body.
  ///
  /// In en, this message translates to:
  /// **'Settings, trusted peer fingerprints, transfer history, and the 5 MB rolling sanitized log stay strictly on your device. Ephemeral clipboard drops auto-expire after 15 minutes.'**
  String get privacySection2Body;

  /// No description provided for @privacySection3Title.
  ///
  /// In en, this message translates to:
  /// **'3. Optional Zero-PII Anonymous Stats (Default OFF)'**
  String get privacySection3Title;

  /// No description provided for @privacySection3Body.
  ///
  /// In en, this message translates to:
  /// **'If you explicitly opt in, only coarse metrics (app version, OS, transport class, wire error code, size/speed bucket) are sent over HTTPS with IP headers stripped at the edge. No data is shared with third parties, and you can withdraw consent at any time in Settings.'**
  String get privacySection3Body;

  /// No description provided for @settingsOpenWebPolicy.
  ///
  /// In en, this message translates to:
  /// **'Open Web Policy'**
  String get settingsOpenWebPolicy;

  /// No description provided for @updateCheckDisabledTitle.
  ///
  /// In en, this message translates to:
  /// **'Update Check Disabled'**
  String get updateCheckDisabledTitle;

  /// No description provided for @updateCheckDisabledBody.
  ///
  /// In en, this message translates to:
  /// **'Update checks are disabled at compile time (DISABLE_UPDATE_CHECK=true). Please update through your system package manager or app store.'**
  String get updateCheckDisabledBody;

  /// No description provided for @updateLatestInstalled.
  ///
  /// In en, this message translates to:
  /// **'Latest: v{latest}  (Installed: v{installed})'**
  String updateLatestInstalled(String latest, String installed);

  /// No description provided for @updateMinRecommended.
  ///
  /// In en, this message translates to:
  /// **'Minimum recommended version is v{version}. Updating is strongly advised.'**
  String updateMinRecommended(String version);

  /// No description provided for @updateWhatsNew.
  ///
  /// In en, this message translates to:
  /// **'What\'s New'**
  String get updateWhatsNew;

  /// No description provided for @updateDownloadAction.
  ///
  /// In en, this message translates to:
  /// **'Download Update'**
  String get updateDownloadAction;

  /// No description provided for @updateUpToDateTitle.
  ///
  /// In en, this message translates to:
  /// **'You\'re Up to Date'**
  String get updateUpToDateTitle;

  /// No description provided for @updateUpToDateBody.
  ///
  /// In en, this message translates to:
  /// **'{appName} v{version} is the latest available release.'**
  String updateUpToDateBody(String appName, String version);

  /// No description provided for @updateCheckUnavailableTitle.
  ///
  /// In en, this message translates to:
  /// **'Update Check Unavailable'**
  String get updateCheckUnavailableTitle;

  /// No description provided for @updateCheckUnavailableBody.
  ///
  /// In en, this message translates to:
  /// **'Could not reach {url}. PeerBolt works fully offline — try again when connected to the internet.'**
  String updateCheckUnavailableBody(String url);

  /// No description provided for @diagnosticsModalTitle.
  ///
  /// In en, this message translates to:
  /// **'Sanitized Diagnostics Export'**
  String get diagnosticsModalTitle;

  /// No description provided for @diagnosticsSaveJson.
  ///
  /// In en, this message translates to:
  /// **'Save JSON file'**
  String get diagnosticsSaveJson;

  /// No description provided for @diagnosticsSavedFile.
  ///
  /// In en, this message translates to:
  /// **'Saved {fileName}'**
  String diagnosticsSavedFile(String fileName);

  /// No description provided for @diagnosticsSaveFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save diagnostics: {error}'**
  String diagnosticsSaveFailed(String error);

  /// No description provided for @diagnosticsCopyTooltip.
  ///
  /// In en, this message translates to:
  /// **'Copy to clipboard'**
  String get diagnosticsCopyTooltip;

  /// No description provided for @diagnosticsCopied.
  ///
  /// In en, this message translates to:
  /// **'Diagnostics copied to clipboard'**
  String get diagnosticsCopied;

  /// No description provided for @diagnosticsReportGitHubTooltip.
  ///
  /// In en, this message translates to:
  /// **'Report an issue on GitHub'**
  String get diagnosticsReportGitHubTooltip;

  /// No description provided for @diagnosticsModalDescription.
  ///
  /// In en, this message translates to:
  /// **'Includes OS/app version, crypto backend, interface summary, firewall status, and up to 200 sanitized wire error codes. Usernames, file paths, and IP addresses are stripped.'**
  String get diagnosticsModalDescription;

  /// No description provided for @settingsSectionDeviceStorage.
  ///
  /// In en, this message translates to:
  /// **'Device & Storage'**
  String get settingsSectionDeviceStorage;

  /// No description provided for @settingsRenameAction.
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get settingsRenameAction;

  /// No description provided for @settingsReceiveFolderTitle.
  ///
  /// In en, this message translates to:
  /// **'Receive Folder'**
  String get settingsReceiveFolderTitle;

  /// No description provided for @settingsChangeAction.
  ///
  /// In en, this message translates to:
  /// **'Change'**
  String get settingsChangeAction;

  /// No description provided for @settingsResetDownloads.
  ///
  /// In en, this message translates to:
  /// **'Reset to Default Downloads/PeerBolt'**
  String get settingsResetDownloads;

  /// No description provided for @settingsAllFilesAccessTitle.
  ///
  /// In en, this message translates to:
  /// **'All Files Access (Zero-Copy)'**
  String get settingsAllFilesAccessTitle;

  /// No description provided for @settingsAllFilesGranted.
  ///
  /// In en, this message translates to:
  /// **'Granted — direct public Downloads & fast large-file sending'**
  String get settingsAllFilesGranted;

  /// No description provided for @settingsAllFilesRequired.
  ///
  /// In en, this message translates to:
  /// **'Required for public folder receiving and zero-copy sending'**
  String get settingsAllFilesRequired;

  /// No description provided for @settingsGrantAction.
  ///
  /// In en, this message translates to:
  /// **'Grant'**
  String get settingsGrantAction;

  /// No description provided for @settingsSectionConflictPolicy.
  ///
  /// In en, this message translates to:
  /// **'File Conflict Policy'**
  String get settingsSectionConflictPolicy;

  /// No description provided for @settingsConflictAutoRenameTitle.
  ///
  /// In en, this message translates to:
  /// **'Auto-rename (recommended)'**
  String get settingsConflictAutoRenameTitle;

  /// No description provided for @settingsConflictAutoRenameSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Saves duplicates as \"file (1).ext\" and merges folders safely'**
  String get settingsConflictAutoRenameSubtitle;

  /// No description provided for @settingsConflictSkipTitle.
  ///
  /// In en, this message translates to:
  /// **'Skip existing files'**
  String get settingsConflictSkipTitle;

  /// No description provided for @settingsConflictSkipSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Keeps existing files untouched and skips transferring duplicates'**
  String get settingsConflictSkipSubtitle;

  /// No description provided for @settingsConflictOverwriteTitle.
  ///
  /// In en, this message translates to:
  /// **'Overwrite existing files'**
  String get settingsConflictOverwriteTitle;

  /// No description provided for @settingsConflictOverwriteSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Replaces existing files after verification; re-transfers completed files instead of skipping them on re-send'**
  String get settingsConflictOverwriteSubtitle;

  /// No description provided for @settingsConflictOverwriteWarning.
  ///
  /// In en, this message translates to:
  /// **'Warning: Overwrite replaces existing files with matching names once the new file finishes verifying, and re-transfers already-completed files in a re-sent folder from scratch instead of skipping them.'**
  String get settingsConflictOverwriteWarning;

  /// No description provided for @settingsSectionSpeedUnits.
  ///
  /// In en, this message translates to:
  /// **'Speed Display Units'**
  String get settingsSectionSpeedUnits;

  /// No description provided for @settingsSectionLinkPrefs.
  ///
  /// In en, this message translates to:
  /// **'Link Preferences'**
  String get settingsSectionLinkPrefs;

  /// No description provided for @settingsLinkAllTitle.
  ///
  /// In en, this message translates to:
  /// **'Use all available links (Aggressive LAN)'**
  String get settingsLinkAllTitle;

  /// No description provided for @settingsLinkAllSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Races Thunderbolt, 2.5G/1G Ethernet, and Wi-Fi simultaneously'**
  String get settingsLinkAllSubtitle;

  /// No description provided for @settingsLinkPreferWiredTitle.
  ///
  /// In en, this message translates to:
  /// **'Prefer wired links'**
  String get settingsLinkPreferWiredTitle;

  /// No description provided for @settingsLinkPreferWiredSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Prioritizes Thunderbolt and Ethernet over Wi-Fi'**
  String get settingsLinkPreferWiredSubtitle;

  /// No description provided for @settingsLinkWiredOnlyTitle.
  ///
  /// In en, this message translates to:
  /// **'Wired only'**
  String get settingsLinkWiredOnlyTitle;

  /// No description provided for @settingsLinkWiredOnlySubtitle.
  ///
  /// In en, this message translates to:
  /// **'Disables transfers over wireless adapters'**
  String get settingsLinkWiredOnlySubtitle;

  /// No description provided for @settingsSectionPrivacyLogging.
  ///
  /// In en, this message translates to:
  /// **'Privacy & Logging'**
  String get settingsSectionPrivacyLogging;

  /// No description provided for @settingsTrayTitle.
  ///
  /// In en, this message translates to:
  /// **'Keep Running in System Tray'**
  String get settingsTrayTitle;

  /// No description provided for @settingsTrayUnavailable.
  ///
  /// In en, this message translates to:
  /// **'AppIndicator tray is unavailable on this desktop (e.g., stock GNOME) — closing the window will exit normally.'**
  String get settingsTrayUnavailable;

  /// No description provided for @settingsTraySubtitle.
  ///
  /// In en, this message translates to:
  /// **'Closing the window hides PeerBolt to the system tray so nearby devices can keep sending files.'**
  String get settingsTraySubtitle;

  /// No description provided for @settingsLaunchAtLoginTitle.
  ///
  /// In en, this message translates to:
  /// **'Launch at Login'**
  String get settingsLaunchAtLoginTitle;

  /// No description provided for @settingsLaunchAtLoginSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Automatically start PeerBolt when you sign in to your desktop.'**
  String get settingsLaunchAtLoginSubtitle;

  /// No description provided for @settingsAutoClearClipboardTitle.
  ///
  /// In en, this message translates to:
  /// **'Auto-Clear Received Clipboard Text'**
  String get settingsAutoClearClipboardTitle;

  /// No description provided for @settingsAutoClearClipboardActive.
  ///
  /// In en, this message translates to:
  /// **'Clears auto-copied clipboard text after {seconds} seconds if unchanged.'**
  String settingsAutoClearClipboardActive(int seconds);

  /// No description provided for @settingsAutoClearClipboardInactive.
  ///
  /// In en, this message translates to:
  /// **'Optional: automatically clear sensitive auto-copied clipboard text after a short delay.'**
  String get settingsAutoClearClipboardInactive;

  /// No description provided for @settingsDimScreenTitle.
  ///
  /// In en, this message translates to:
  /// **'Keep Screen Dimmed During Transfers'**
  String get settingsDimScreenTitle;

  /// No description provided for @settingsDimScreenSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Dims screen brightness while awake to save battery and reduce heat on multi-GB transfers.'**
  String get settingsDimScreenSubtitle;

  /// No description provided for @settingsUnredactedLogTitle.
  ///
  /// In en, this message translates to:
  /// **'Unredacted Debug Logging'**
  String get settingsUnredactedLogTitle;

  /// No description provided for @settingsUnredactedLogSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Includes exact file paths and IP addresses in peerbolt.log (5 MB rolling cap). Keep disabled for privacy.'**
  String get settingsUnredactedLogSubtitle;

  /// No description provided for @settingsAnonymousStatsTitle.
  ///
  /// In en, this message translates to:
  /// **'Anonymous Usage Stats (Optional)'**
  String get settingsAnonymousStatsTitle;

  /// No description provided for @settingsStatsCompiledOut.
  ///
  /// In en, this message translates to:
  /// **'Disabled at compile time (DISABLE_TELEMETRY).'**
  String get settingsStatsCompiledOut;

  /// No description provided for @settingsStatsSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Default OFF. Sends only coarse version, OS, transport, error code, and size/speed buckets — zero filenames, IPs, or device IDs.'**
  String get settingsStatsSubtitle;

  /// No description provided for @settingsPrivacyPolicySubtitle.
  ///
  /// In en, this message translates to:
  /// **'Offline-first P2P · Zero third-party sharing · {domain}/privacy'**
  String settingsPrivacyPolicySubtitle(String domain);

  /// No description provided for @settingsShareAppLinkSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Invite a nearby device · {domain}/downloads'**
  String settingsShareAppLinkSubtitle(String domain);

  /// No description provided for @settingsLicensesSubtitle.
  ///
  /// In en, this message translates to:
  /// **'{appName} {appVersion} · Third-party attributions'**
  String settingsLicensesSubtitle(String appName, String appVersion);

  /// No description provided for @settingsAutoUpdateTitle.
  ///
  /// In en, this message translates to:
  /// **'Automatic Update Checks'**
  String get settingsAutoUpdateTitle;

  /// No description provided for @settingsAutoUpdateCompiledOut.
  ///
  /// In en, this message translates to:
  /// **'Disabled at compile time (DISABLE_UPDATE_CHECK).'**
  String get settingsAutoUpdateCompiledOut;

  /// No description provided for @settingsAutoUpdateSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Checks static updates.json over HTTPS with zero device IDs; silent no-op offline.'**
  String get settingsAutoUpdateSubtitle;

  /// No description provided for @settingsCheckUpdatesTitle.
  ///
  /// In en, this message translates to:
  /// **'Check for Updates'**
  String get settingsCheckUpdatesTitle;

  /// No description provided for @settingsCheckUpdatesManaged.
  ///
  /// In en, this message translates to:
  /// **'v{version} · Managed by package distribution'**
  String settingsCheckUpdatesManaged(String version);

  /// No description provided for @settingsCheckUpdatesInstalled.
  ///
  /// In en, this message translates to:
  /// **'Installed: v{version} · {domain}/updates.json'**
  String settingsCheckUpdatesInstalled(String version, String domain);

  /// No description provided for @settingsIdentityKeyTitle.
  ///
  /// In en, this message translates to:
  /// **'Identity Key Protection'**
  String get settingsIdentityKeyTitle;

  /// No description provided for @settingsKeyWrapActive.
  ///
  /// In en, this message translates to:
  /// **'Hardware KeyWrap active ({backend})'**
  String settingsKeyWrapActive(String backend);

  /// No description provided for @settingsKeyWrapFallback.
  ///
  /// In en, this message translates to:
  /// **'Wrapped key file present (software fallback)'**
  String get settingsKeyWrapFallback;

  /// No description provided for @settingsKeyWrapSoftware.
  ///
  /// In en, this message translates to:
  /// **'Software key storage (no OS hardware keystore on this platform)'**
  String get settingsKeyWrapSoftware;

  /// No description provided for @settingsCryptoBackendTitle.
  ///
  /// In en, this message translates to:
  /// **'Transport Crypto Backend'**
  String get settingsCryptoBackendTitle;

  /// No description provided for @settingsLinuxFirewallTitle.
  ///
  /// In en, this message translates to:
  /// **'Linux Firewall Rules (41330–41349/tcp, 41318 & 5353/udp)'**
  String get settingsLinuxFirewallTitle;

  /// No description provided for @settingsCopyCommand.
  ///
  /// In en, this message translates to:
  /// **'Copy {tool} command'**
  String settingsCopyCommand(String tool);

  /// No description provided for @settingsCopiedCommand.
  ///
  /// In en, this message translates to:
  /// **'Copied {tool} command'**
  String settingsCopiedCommand(String tool);

  /// No description provided for @shareAppDialogTitle.
  ///
  /// In en, this message translates to:
  /// **'Share {appName}'**
  String shareAppDialogTitle(String appName);

  /// No description provided for @shareAppDialogBody.
  ///
  /// In en, this message translates to:
  /// **'Scan this QR code on another phone or computer to download {appName}.'**
  String shareAppDialogBody(String appName);

  /// No description provided for @shareAppCopiedLink.
  ///
  /// In en, this message translates to:
  /// **'Copied download link'**
  String get shareAppCopiedLink;

  /// No description provided for @mainDeviceNotSeenYet.
  ///
  /// In en, this message translates to:
  /// **'Device not seen yet — tap a nearby device to send.'**
  String get mainDeviceNotSeenYet;

  /// No description provided for @mainSendingDirectly.
  ///
  /// In en, this message translates to:
  /// **'Sending directly to {peerName} (#{session})…'**
  String mainSendingDirectly(String peerName, int session);

  /// No description provided for @mainDirectShareFailed.
  ///
  /// In en, this message translates to:
  /// **'Direct share failed: {error}'**
  String mainDirectShareFailed(String error);

  /// No description provided for @mainPairedAndTrusted.
  ///
  /// In en, this message translates to:
  /// **'Paired & trusted: {peerName}'**
  String mainPairedAndTrusted(String peerName);

  /// No description provided for @mainPreallocatedAcross.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{{size} is currently pre-allocated across 1 incomplete file.} other{{size} is currently pre-allocated across {count} incomplete files.}}'**
  String mainPreallocatedAcross(String size, int count);

  /// No description provided for @mainInspectPartials.
  ///
  /// In en, this message translates to:
  /// **'Inspect Partials'**
  String get mainInspectPartials;

  /// No description provided for @mainKeepForResume.
  ///
  /// In en, this message translates to:
  /// **'Keep for Resume'**
  String get mainKeepForResume;

  /// No description provided for @mainKeepAnyway.
  ///
  /// In en, this message translates to:
  /// **'Keep Anyway'**
  String get mainKeepAnyway;

  /// No description provided for @mainCleanedFreed.
  ///
  /// In en, this message translates to:
  /// **'Cleaned incomplete files — freed {size}'**
  String mainCleanedFreed(String size);

  /// No description provided for @mainCleanAndFree.
  ///
  /// In en, this message translates to:
  /// **'Clean & Free {size}'**
  String mainCleanAndFree(String size);

  /// No description provided for @mainUpdateRequiredTitle.
  ///
  /// In en, this message translates to:
  /// **'Update Required'**
  String get mainUpdateRequiredTitle;

  /// No description provided for @mainProtocolIncompatibleBody.
  ///
  /// In en, this message translates to:
  /// **'This device (v{appVersion}) and the other device are running incompatible protocol versions.\n\nUpdate {appName} on the older device — or update both devices to the latest release — and try again.'**
  String mainProtocolIncompatibleBody(String appVersion, String appName);

  /// No description provided for @mainCheckThisDevice.
  ///
  /// In en, this message translates to:
  /// **'Check This Device'**
  String get mainCheckThisDevice;

  /// No description provided for @mainOpenDownloads.
  ///
  /// In en, this message translates to:
  /// **'Open Downloads'**
  String get mainOpenDownloads;

  /// No description provided for @mainInstalledLatest.
  ///
  /// In en, this message translates to:
  /// **'Installed: v{installed}  →  Latest: v{latest}'**
  String mainInstalledLatest(String installed, String latest);

  /// No description provided for @sasIdentityChangedWarning.
  ///
  /// In en, this message translates to:
  /// **'WARNING: {peerName}\'s cryptographic identity changed! Only confirm if you know this device was reinstalled or reset.'**
  String sasIdentityChangedWarning(String peerName);

  /// No description provided for @sasPeerLabel.
  ///
  /// In en, this message translates to:
  /// **'Peer: {peerName}'**
  String sasPeerLabel(String peerName);

  /// No description provided for @sasCompareCodeHint.
  ///
  /// In en, this message translates to:
  /// **'Compare the security code on both screens to defeat network interception:'**
  String get sasCompareCodeHint;

  /// No description provided for @sasSemanticsPin.
  ///
  /// In en, this message translates to:
  /// **'Pairing security code: {pin}'**
  String sasSemanticsPin(String pin);

  /// No description provided for @sasSemanticsWords.
  ///
  /// In en, this message translates to:
  /// **'High assurance security words: {words}'**
  String sasSemanticsWords(String words);

  /// No description provided for @sasKeyChangeAck.
  ///
  /// In en, this message translates to:
  /// **'I verified {peerName} was reset/reinstalled and the codes match'**
  String sasKeyChangeAck(String peerName);

  /// No description provided for @offerExecutableWarning.
  ///
  /// In en, this message translates to:
  /// **'Warning: incoming transfer contains executable files or scripts. Exercise caution.'**
  String get offerExecutableWarning;

  /// No description provided for @offerFromSender.
  ///
  /// In en, this message translates to:
  /// **'From: {senderName}'**
  String offerFromSender(String senderName);

  /// No description provided for @offerTotalSizeLabel.
  ///
  /// In en, this message translates to:
  /// **'Total Size:'**
  String get offerTotalSizeLabel;

  /// No description provided for @offerEstimating.
  ///
  /// In en, this message translates to:
  /// **'estimating…'**
  String get offerEstimating;

  /// No description provided for @offerItemsList.
  ///
  /// In en, this message translates to:
  /// **'Items: {items}'**
  String offerItemsList(String items);

  /// No description provided for @offerPolicyAutoRename.
  ///
  /// In en, this message translates to:
  /// **'Auto Rename (name (1))'**
  String get offerPolicyAutoRename;

  /// No description provided for @offerPolicyOverwrite.
  ///
  /// In en, this message translates to:
  /// **'Overwrite'**
  String get offerPolicyOverwrite;

  /// No description provided for @offerPolicyOverwriteWarning.
  ///
  /// In en, this message translates to:
  /// **'Existing files with the same name will be replaced after verification. Already-completed files in a re-sent folder will also be transferred again.'**
  String get offerPolicyOverwriteWarning;

  /// No description provided for @offerPolicySkip.
  ///
  /// In en, this message translates to:
  /// **'Skip Existing'**
  String get offerPolicySkip;

  /// No description provided for @offerAllowStorageHint.
  ///
  /// In en, this message translates to:
  /// **'Allow file access to save in Downloads/PeerBolt, then tap Accept again.'**
  String get offerAllowStorageHint;

  /// No description provided for @offerDeclineAndMute.
  ///
  /// In en, this message translates to:
  /// **'Decline & Mute for this session'**
  String get offerDeclineAndMute;

  /// No description provided for @offerMutedSender.
  ///
  /// In en, this message translates to:
  /// **'Muted offers from {senderName} for this session'**
  String offerMutedSender(String senderName);

  /// No description provided for @actionUndo.
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get actionUndo;

  /// No description provided for @quickTextCopyAction.
  ///
  /// In en, this message translates to:
  /// **'Copy Text'**
  String get quickTextCopyAction;

  /// No description provided for @quickTextCopied.
  ///
  /// In en, this message translates to:
  /// **'Copied received text to clipboard'**
  String get quickTextCopied;

  /// No description provided for @quickTextOpenLink.
  ///
  /// In en, this message translates to:
  /// **'Open Link'**
  String get quickTextOpenLink;

  /// No description provided for @quickTextOpenLinkFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not open link — copied to clipboard instead.'**
  String get quickTextOpenLinkFailed;

  /// No description provided for @clipboardMediaMeta.
  ///
  /// In en, this message translates to:
  /// **'From {senderName} • {size} (ephemeral)'**
  String clipboardMediaMeta(String senderName, String size);

  /// No description provided for @clipboardMediaPreviewUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Preview unavailable — use Open or Save to Downloads.'**
  String get clipboardMediaPreviewUnavailable;

  /// No description provided for @clipboardMediaEphemeralNote.
  ///
  /// In en, this message translates to:
  /// **'Staged ephemerally — save to Downloads to keep permanently.'**
  String get clipboardMediaEphemeralNote;

  /// No description provided for @clipboardMediaSaveToDownloads.
  ///
  /// In en, this message translates to:
  /// **'Save to Downloads'**
  String get clipboardMediaSaveToDownloads;

  /// No description provided for @clipboardMediaSavedTo.
  ///
  /// In en, this message translates to:
  /// **'Saved to {fileName}'**
  String clipboardMediaSavedTo(String fileName);

  /// No description provided for @clipboardMediaSaveFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save item: {error}'**
  String clipboardMediaSaveFailed(String error);

  /// No description provided for @activityExportRecordsTitle.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Export 1 Transfer Record (JSON)} other{Export {count} Transfer Records (JSON)}}'**
  String activityExportRecordsTitle(int count);

  /// No description provided for @activityAnonymizedTitle.
  ///
  /// In en, this message translates to:
  /// **'Anonymized (Privacy-Safe)'**
  String get activityAnonymizedTitle;

  /// No description provided for @activityCopiedRecords.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Copied 1 record as JSON.} other{Copied {count} records as JSON.}}'**
  String activityCopiedRecords(int count);

  /// No description provided for @activityCopiedAnonRecords.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Copied 1 anonymized record as JSON.} other{Copied {count} anonymized records as JSON.}}'**
  String activityCopiedAnonRecords(int count);

  /// No description provided for @activitySentTo.
  ///
  /// In en, this message translates to:
  /// **'Sent to {peerName}'**
  String activitySentTo(String peerName);

  /// No description provided for @activityReceivedFrom.
  ///
  /// In en, this message translates to:
  /// **'Received from {peerName}'**
  String activityReceivedFrom(String peerName);

  /// No description provided for @metricStatus.
  ///
  /// In en, this message translates to:
  /// **'Status'**
  String get metricStatus;

  /// No description provided for @metricSize.
  ///
  /// In en, this message translates to:
  /// **'Size'**
  String get metricSize;

  /// No description provided for @metricDuration.
  ///
  /// In en, this message translates to:
  /// **'Duration'**
  String get metricDuration;

  /// No description provided for @metricAvgSpeed.
  ///
  /// In en, this message translates to:
  /// **'Avg Speed'**
  String get metricAvgSpeed;

  /// No description provided for @metricPeakSpeed.
  ///
  /// In en, this message translates to:
  /// **'Peak Speed'**
  String get metricPeakSpeed;

  /// No description provided for @metricFiles.
  ///
  /// In en, this message translates to:
  /// **'Files'**
  String get metricFiles;

  /// No description provided for @metricSymlinksSkipped.
  ///
  /// In en, this message translates to:
  /// **'Symlinks Skipped'**
  String get metricSymlinksSkipped;

  /// No description provided for @metricMethod.
  ///
  /// In en, this message translates to:
  /// **'Method'**
  String get metricMethod;

  /// No description provided for @metricLink.
  ///
  /// In en, this message translates to:
  /// **'Link'**
  String get metricLink;

  /// No description provided for @metricActivePath.
  ///
  /// In en, this message translates to:
  /// **'Active Path'**
  String get metricActivePath;

  /// No description provided for @metricStreams.
  ///
  /// In en, this message translates to:
  /// **'Streams'**
  String get metricStreams;

  /// No description provided for @metricRtt.
  ///
  /// In en, this message translates to:
  /// **'RTT'**
  String get metricRtt;

  /// No description provided for @metricBottleneck.
  ///
  /// In en, this message translates to:
  /// **'Bottleneck'**
  String get metricBottleneck;

  /// No description provided for @metricTcpRetrans.
  ///
  /// In en, this message translates to:
  /// **'TCP Retrans'**
  String get metricTcpRetrans;

  /// No description provided for @metricKernelRtt.
  ///
  /// In en, this message translates to:
  /// **'Kernel RTT'**
  String get metricKernelRtt;

  /// No description provided for @metricWifi.
  ///
  /// In en, this message translates to:
  /// **'Wi-Fi'**
  String get metricWifi;

  /// No description provided for @metricSignal.
  ///
  /// In en, this message translates to:
  /// **'Signal'**
  String get metricSignal;

  /// No description provided for @metricPhyLink.
  ///
  /// In en, this message translates to:
  /// **'PHY Link'**
  String get metricPhyLink;

  /// No description provided for @metricCollision.
  ///
  /// In en, this message translates to:
  /// **'Collision'**
  String get metricCollision;

  /// No description provided for @metricPeakStreams.
  ///
  /// In en, this message translates to:
  /// **'Peak Streams'**
  String get metricPeakStreams;

  /// No description provided for @metricCipher.
  ///
  /// In en, this message translates to:
  /// **'Cipher'**
  String get metricCipher;

  /// No description provided for @metricCryptoBackend.
  ///
  /// In en, this message translates to:
  /// **'Crypto Backend'**
  String get metricCryptoBackend;

  /// No description provided for @metricCompression.
  ///
  /// In en, this message translates to:
  /// **'Compression'**
  String get metricCompression;

  /// No description provided for @metricCompressionRaw.
  ///
  /// In en, this message translates to:
  /// **'Raw'**
  String get metricCompressionRaw;

  /// No description provided for @metricResumed.
  ///
  /// In en, this message translates to:
  /// **'Resumed'**
  String get metricResumed;

  /// No description provided for @metricResumedReused.
  ///
  /// In en, this message translates to:
  /// **'{size} reused'**
  String metricResumedReused(String size);

  /// No description provided for @metricHashRetries.
  ///
  /// In en, this message translates to:
  /// **'Hash Retries'**
  String get metricHashRetries;

  /// No description provided for @metricPeerOs.
  ///
  /// In en, this message translates to:
  /// **'Peer OS'**
  String get metricPeerOs;

  /// No description provided for @metricPeerApp.
  ///
  /// In en, this message translates to:
  /// **'Peer App'**
  String get metricPeerApp;

  /// No description provided for @metricPlatform.
  ///
  /// In en, this message translates to:
  /// **'Platform'**
  String get metricPlatform;

  /// No description provided for @activityThroughputTimeline.
  ///
  /// In en, this message translates to:
  /// **'Throughput Timeline (1 Hz)'**
  String get activityThroughputTimeline;

  /// No description provided for @activitySavedTo.
  ///
  /// In en, this message translates to:
  /// **'Saved to: {dir}'**
  String activitySavedTo(String dir);

  /// No description provided for @activityItemsHeading.
  ///
  /// In en, this message translates to:
  /// **'Items:'**
  String get activityItemsHeading;

  /// No description provided for @activityExportJson.
  ///
  /// In en, this message translates to:
  /// **'Export JSON'**
  String get activityExportJson;

  /// No description provided for @activityOpenFolder.
  ///
  /// In en, this message translates to:
  /// **'Open Folder'**
  String get activityOpenFolder;

  /// No description provided for @activityCancelSelection.
  ///
  /// In en, this message translates to:
  /// **'Cancel selection'**
  String get activityCancelSelection;

  /// No description provided for @activitySelectedCount.
  ///
  /// In en, this message translates to:
  /// **'{count} selected'**
  String activitySelectedCount(int count);

  /// No description provided for @activityCompletedTotal.
  ///
  /// In en, this message translates to:
  /// **'{count} completed · {size} total'**
  String activityCompletedTotal(int count, String size);

  /// No description provided for @activityRecordedTransfers.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 total recorded transfer} other{{count} total recorded transfers}}'**
  String activityRecordedTransfers(int count);

  /// No description provided for @activitySelectAction.
  ///
  /// In en, this message translates to:
  /// **'Select'**
  String get activitySelectAction;

  /// No description provided for @activityClearHistoryTitle.
  ///
  /// In en, this message translates to:
  /// **'Clear Transfer History?'**
  String get activityClearHistoryTitle;

  /// No description provided for @activityClearHistoryBody.
  ///
  /// In en, this message translates to:
  /// **'This only clears the transfer log. Your received files on disk will not be deleted.'**
  String get activityClearHistoryBody;

  /// No description provided for @activityClearLog.
  ///
  /// In en, this message translates to:
  /// **'Clear Log'**
  String get activityClearLog;

  /// No description provided for @activityClearAction.
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get activityClearAction;

  /// No description provided for @activityHistoryEmpty.
  ///
  /// In en, this message translates to:
  /// **'No transfers recorded yet.\nCompleted, paused, and failed runs with speed metrics will appear here.'**
  String get activityHistoryEmpty;

  /// No description provided for @activityToPeerTime.
  ///
  /// In en, this message translates to:
  /// **'To {peerName} · {time}'**
  String activityToPeerTime(String peerName, String time);

  /// No description provided for @activityFromPeerTime.
  ///
  /// In en, this message translates to:
  /// **'From {peerName} · {time}'**
  String activityFromPeerTime(String peerName, String time);

  /// No description provided for @activityRowMetrics.
  ///
  /// In en, this message translates to:
  /// **'{size} · Avg {avgSpeed} · Peak {peakSpeed} · {duration}'**
  String activityRowMetrics(
      String size, String avgSpeed, String peakSpeed, String duration);

  /// No description provided for @activitySkippedSymlinksSuffix.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{ · 1 symlink skipped} other{ · {count} symlinks skipped}}'**
  String activitySkippedSymlinksSuffix(int count);

  /// No description provided for @activityRemoveFromHistory.
  ///
  /// In en, this message translates to:
  /// **'Remove from history'**
  String get activityRemoveFromHistory;

  /// No description provided for @activityDeleteFileTitle.
  ///
  /// In en, this message translates to:
  /// **'Delete File?'**
  String get activityDeleteFileTitle;

  /// No description provided for @activityDeleteFileBody.
  ///
  /// In en, this message translates to:
  /// **'Permanently delete \"{fileName}\" ({size}) from disk?'**
  String activityDeleteFileBody(String fileName, String size);

  /// No description provided for @actionDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get actionDelete;

  /// No description provided for @activityDeleteFailed.
  ///
  /// In en, this message translates to:
  /// **'Delete failed: {error}'**
  String activityDeleteFailed(String error);

  /// No description provided for @activityIndexedGallery.
  ///
  /// In en, this message translates to:
  /// **'Indexed {count} file(s) for Gallery'**
  String activityIndexedGallery(int count);

  /// No description provided for @activityRefreshFiles.
  ///
  /// In en, this message translates to:
  /// **'Refresh files'**
  String get activityRefreshFiles;

  /// No description provided for @activityItemsWithSize.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 item · {size}} other{{count} items · {size}}}'**
  String activityItemsWithSize(int count, String size);

  /// No description provided for @activityScanGallery.
  ///
  /// In en, this message translates to:
  /// **'Scan Gallery'**
  String get activityScanGallery;

  /// No description provided for @activityReceivedEmpty.
  ///
  /// In en, this message translates to:
  /// **'No received files found in this folder yet.'**
  String get activityReceivedEmpty;

  /// No description provided for @activityFolderLabel.
  ///
  /// In en, this message translates to:
  /// **'Folder'**
  String get activityFolderLabel;

  /// No description provided for @activityNoAppToOpen.
  ///
  /// In en, this message translates to:
  /// **'No app found to open this file.'**
  String get activityNoAppToOpen;

  /// No description provided for @activityDeleteFileTooltip.
  ///
  /// In en, this message translates to:
  /// **'Delete file'**
  String get activityDeleteFileTooltip;

  /// No description provided for @nearbyPairDeviceTitle.
  ///
  /// In en, this message translates to:
  /// **'Pair Device with QR or Code'**
  String get nearbyPairDeviceTitle;

  /// No description provided for @nearbyPeerBoltQr.
  ///
  /// In en, this message translates to:
  /// **'PeerBolt QR'**
  String get nearbyPeerBoltQr;

  /// No description provided for @nearbyWifiJoinQr.
  ///
  /// In en, this message translates to:
  /// **'Wi-Fi Join QR'**
  String get nearbyWifiJoinQr;

  /// No description provided for @nearbyHotspotBanner.
  ///
  /// In en, this message translates to:
  /// **'Hotspot: {ssid} · {band} · Pass: {passphrase}'**
  String nearbyHotspotBanner(String ssid, String band, String passphrase);

  /// No description provided for @nearbyNoLocalAddressTitle.
  ///
  /// In en, this message translates to:
  /// **'No Local Wi-Fi / LAN Address Detected'**
  String get nearbyNoLocalAddressTitle;

  /// No description provided for @nearbyNoLocalAddressBody.
  ///
  /// In en, this message translates to:
  /// **'Cellular and loopback (127.0.0.1) addresses cannot be used for local transfers. Join the same Wi-Fi or turn on a Hotspot, then tap Refresh.'**
  String get nearbyNoLocalAddressBody;

  /// No description provided for @nearbyRefreshNetwork.
  ///
  /// In en, this message translates to:
  /// **'Refresh Network'**
  String get nearbyRefreshNetwork;

  /// No description provided for @nearbyCopyPairingCode.
  ///
  /// In en, this message translates to:
  /// **'Copy pairing code'**
  String get nearbyCopyPairingCode;

  /// No description provided for @nearbyCopiedPairingCode.
  ///
  /// In en, this message translates to:
  /// **'Copied pairing code {code}'**
  String nearbyCopiedPairingCode(String code);

  /// No description provided for @nearbyFullIpCodeHint.
  ///
  /// In en, this message translates to:
  /// **'Full-IP Code (works across campus/enterprise subnets)'**
  String get nearbyFullIpCodeHint;

  /// No description provided for @nearbyCopyFullIpCode.
  ///
  /// In en, this message translates to:
  /// **'Copy full-IP code'**
  String get nearbyCopyFullIpCode;

  /// No description provided for @nearbyCopiedFullIpCode.
  ///
  /// In en, this message translates to:
  /// **'Copied full-IP code {code}'**
  String nearbyCopiedFullIpCode(String code);

  /// No description provided for @nearbyWifiQrHint.
  ///
  /// In en, this message translates to:
  /// **'That is a Wi-Fi network QR code — scan it with your phone\'s Camera app to join the Wi-Fi first.'**
  String get nearbyWifiQrHint;

  /// No description provided for @nearbyUnrecognizedQr.
  ///
  /// In en, this message translates to:
  /// **'Unrecognized QR code. Scan a PeerBolt pairing QR.'**
  String get nearbyUnrecognizedQr;

  /// No description provided for @nearbyPairingQrScannedTitle.
  ///
  /// In en, this message translates to:
  /// **'Pairing QR Scanned'**
  String get nearbyPairingQrScannedTitle;

  /// No description provided for @nearbyReadyToConnect.
  ///
  /// In en, this message translates to:
  /// **'Ready to connect to {target}. Choose an action:'**
  String nearbyReadyToConnect(String target);

  /// No description provided for @nearbyReachablePeer.
  ///
  /// In en, this message translates to:
  /// **'Reachable: {name} • {rttMs} ms ({addr})'**
  String nearbyReachablePeer(String name, int rttMs, String addr);

  /// No description provided for @nearbyPeerFallback.
  ///
  /// In en, this message translates to:
  /// **'Peer'**
  String get nearbyPeerFallback;

  /// No description provided for @nearbyPairOnly.
  ///
  /// In en, this message translates to:
  /// **'Pair Only'**
  String get nearbyPairOnly;

  /// No description provided for @nearbyFolderAction.
  ///
  /// In en, this message translates to:
  /// **'Folder'**
  String get nearbyFolderAction;

  /// No description provided for @nearbySendFilesAction.
  ///
  /// In en, this message translates to:
  /// **'Send Files'**
  String get nearbySendFilesAction;

  /// No description provided for @nearbyConnectingForPairing.
  ///
  /// In en, this message translates to:
  /// **'Connecting to peer for pairing...'**
  String get nearbyConnectingForPairing;

  /// No description provided for @nearbyStartingPairingSession.
  ///
  /// In en, this message translates to:
  /// **'Starting pairing session #{session}...'**
  String nearbyStartingPairingSession(int session);

  /// No description provided for @nearbyPairingFailed.
  ///
  /// In en, this message translates to:
  /// **'Pairing failed: {error}'**
  String nearbyPairingFailed(String error);

  /// No description provided for @nearbySendingTextToPeer.
  ///
  /// In en, this message translates to:
  /// **'Sending text to {peerName} (session #{session})...'**
  String nearbySendingTextToPeer(String peerName, int session);

  /// No description provided for @nearbyQuickTextTitle.
  ///
  /// In en, this message translates to:
  /// **'Quick Text / Clipboard Drop'**
  String get nearbyQuickTextTitle;

  /// No description provided for @nearbyPasteAction.
  ///
  /// In en, this message translates to:
  /// **'Paste'**
  String get nearbyPasteAction;

  /// No description provided for @nearbyStagedFromClipboard.
  ///
  /// In en, this message translates to:
  /// **'Staged from clipboard: {summary}'**
  String nearbyStagedFromClipboard(String summary);

  /// No description provided for @nearbyQuickTextHint.
  ///
  /// In en, this message translates to:
  /// **'Paste a link, command, Wi-Fi note, or short message...'**
  String get nearbyQuickTextHint;

  /// No description provided for @nearbyTapDeviceToSend.
  ///
  /// In en, this message translates to:
  /// **'Tap a nearby device to send immediately:'**
  String get nearbyTapDeviceToSend;

  /// No description provided for @nearbyConnectByCodeTitle.
  ///
  /// In en, this message translates to:
  /// **'Connect by Code or IP'**
  String get nearbyConnectByCodeTitle;

  /// No description provided for @nearbyCodeOrIpLabel.
  ///
  /// In en, this message translates to:
  /// **'6-digit PIN, PB- code, or ip:port'**
  String get nearbyCodeOrIpLabel;

  /// No description provided for @nearbyCodeOrIpHint.
  ///
  /// In en, this message translates to:
  /// **'084-073 or 192.168.1.100:41330'**
  String get nearbyCodeOrIpHint;

  /// No description provided for @nearbyFixHint.
  ///
  /// In en, this message translates to:
  /// **'Fix: {hint}'**
  String nearbyFixHint(String hint);

  /// No description provided for @nearbyLocalTargetSubnets.
  ///
  /// In en, this message translates to:
  /// **'Local: {localSubnets}  •  Target: {target}'**
  String nearbyLocalTargetSubnets(String localSubnets, String target);

  /// No description provided for @nearbyTrustedOnlyDevice.
  ///
  /// In en, this message translates to:
  /// **'Trusted-only device'**
  String get nearbyTrustedOnlyDevice;

  /// No description provided for @nearbyReachablePeerFallback.
  ///
  /// In en, this message translates to:
  /// **'Reachable peer'**
  String get nearbyReachablePeerFallback;

  /// No description provided for @nearbyManualConnectTip.
  ///
  /// In en, this message translates to:
  /// **'Tip: Open \"Show Pairing QR\" on the receiving device to see its 6-digit code.'**
  String get nearbyManualConnectTip;

  /// No description provided for @nearbyPairAction.
  ///
  /// In en, this message translates to:
  /// **'Pair'**
  String get nearbyPairAction;

  /// No description provided for @nearbyStartingTransfer.
  ///
  /// In en, this message translates to:
  /// **'Starting transfer session #{session}...'**
  String nearbyStartingTransfer(int session);

  /// No description provided for @nearbyTransferInitFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to initiate transfer: {error}'**
  String nearbyTransferInitFailed(String error);

  /// No description provided for @nearbyStartingFolderTransfer.
  ///
  /// In en, this message translates to:
  /// **'Starting folder transfer session #{session}...'**
  String nearbyStartingFolderTransfer(int session);

  /// No description provided for @nearbyFolderTransferInitFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to initiate folder transfer: {error}'**
  String nearbyFolderTransferInitFailed(String error);

  /// No description provided for @nearbyClipboardEmpty.
  ///
  /// In en, this message translates to:
  /// **'Clipboard is empty (no files, image, or text found).'**
  String get nearbyClipboardEmpty;

  /// No description provided for @nearbyClipboardTooLarge.
  ///
  /// In en, this message translates to:
  /// **'Clipboard text exceeds 1 MB Quick Text limit.'**
  String get nearbyClipboardTooLarge;

  /// No description provided for @nearbyReadyToShareClipboard.
  ///
  /// In en, this message translates to:
  /// **'Ready to share from clipboard: {summary}'**
  String nearbyReadyToShareClipboard(String summary);

  /// No description provided for @nearbyTestingLinkTitle.
  ///
  /// In en, this message translates to:
  /// **'Testing Link to {peerName}'**
  String nearbyTestingLinkTitle(String peerName);

  /// No description provided for @nearbyTestingLinkBody.
  ///
  /// In en, this message translates to:
  /// **'Streaming 3 s encrypted memory-only burst (zero disk I/O)…'**
  String get nearbyTestingLinkBody;

  /// No description provided for @nearbyLinkTestResultTitle.
  ///
  /// In en, this message translates to:
  /// **'Link Test: {peerName}'**
  String nearbyLinkTestResultTitle(String peerName);

  /// No description provided for @nearbyLinkEndpoint.
  ///
  /// In en, this message translates to:
  /// **'Endpoint: {addr}'**
  String nearbyLinkEndpoint(String addr);

  /// No description provided for @nearbyLinkRtt.
  ///
  /// In en, this message translates to:
  /// **'RTT: {rtt}'**
  String nearbyLinkRtt(String rtt);

  /// No description provided for @nearbyLinkCipher.
  ///
  /// In en, this message translates to:
  /// **'Cipher: {cipher}'**
  String nearbyLinkCipher(String cipher);

  /// No description provided for @nearbyLinkRetransmits.
  ///
  /// In en, this message translates to:
  /// **'TCP Retransmits: {count}'**
  String nearbyLinkRetransmits(int count);

  /// No description provided for @nearbyLinkCwnd.
  ///
  /// In en, this message translates to:
  /// **'Congestion Window: {segs} segs'**
  String nearbyLinkCwnd(int segs);

  /// No description provided for @nearbyLinkTestFailed.
  ///
  /// In en, this message translates to:
  /// **'Link speed test failed: {error}'**
  String nearbyLinkTestFailed(String error);

  /// No description provided for @nearbyWinFirewallBody.
  ///
  /// In en, this message translates to:
  /// **'Allow TCP 41330-41349 and UDP 41318/5353 on Private networks so nearby devices can discover and connect to this PC.'**
  String get nearbyWinFirewallBody;

  /// No description provided for @nearbyAllowPorts.
  ///
  /// In en, this message translates to:
  /// **'Allow Ports'**
  String get nearbyAllowPorts;

  /// No description provided for @nearbyCopiedNetsh.
  ///
  /// In en, this message translates to:
  /// **'Copied netsh firewall command to clipboard'**
  String get nearbyCopiedNetsh;

  /// No description provided for @nearbyCopyNetshCommand.
  ///
  /// In en, this message translates to:
  /// **'Copy netsh Command'**
  String get nearbyCopyNetshCommand;

  /// No description provided for @nearbyByCodeAction.
  ///
  /// In en, this message translates to:
  /// **'By Code'**
  String get nearbyByCodeAction;

  /// No description provided for @nearbyClearStagedItems.
  ///
  /// In en, this message translates to:
  /// **'Clear staged items'**
  String get nearbyClearStagedItems;

  /// No description provided for @visibilityEveryone.
  ///
  /// In en, this message translates to:
  /// **'Everyone'**
  String get visibilityEveryone;

  /// No description provided for @visibilityTrustedOnly.
  ///
  /// In en, this message translates to:
  /// **'Trusted Only'**
  String get visibilityTrustedOnly;

  /// No description provided for @visibilityOff.
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get visibilityOff;

  /// No description provided for @nearbyHiddenBanner.
  ///
  /// In en, this message translates to:
  /// **'Hidden from nearby devices — incoming transfers are blocked, but you can still send.'**
  String get nearbyHiddenBanner;

  /// No description provided for @nearbyMutedSendersCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 muted sender this session} other{{count} muted senders this session}}'**
  String nearbyMutedSendersCount(int count);

  /// No description provided for @nearbyUnmuteAll.
  ///
  /// In en, this message translates to:
  /// **'Unmute All'**
  String get nearbyUnmuteAll;

  /// No description provided for @nearbyLookingForDevices.
  ///
  /// In en, this message translates to:
  /// **'Looking for nearby devices...'**
  String get nearbyLookingForDevices;

  /// No description provided for @nearbyNotSeeingDeviceTitle.
  ///
  /// In en, this message translates to:
  /// **'Not seeing your device?'**
  String get nearbyNotSeeingDeviceTitle;

  /// No description provided for @nearbyNotSeeingDeviceTips.
  ///
  /// In en, this message translates to:
  /// **'• Connect both devices to the same Wi-Fi, Ethernet, or a phone Hotspot.\n• Make sure Visibility is set to Everyone (or pair once for Trusted Only).\n• Campus / public Wi-Fi blocking discovery? Pair directly with QR or IP.'**
  String get nearbyNotSeeingDeviceTips;

  /// No description provided for @nearbyShowQrCode.
  ///
  /// In en, this message translates to:
  /// **'Show QR / Code'**
  String get nearbyShowQrCode;

  /// No description provided for @nearbyScanQr.
  ///
  /// In en, this message translates to:
  /// **'Scan QR'**
  String get nearbyScanQr;

  /// No description provided for @nearbyLinuxFirewallBlocking.
  ///
  /// In en, this message translates to:
  /// **'Linux firewall blocking discovery? ({tool})'**
  String nearbyLinuxFirewallBlocking(String tool);

  /// No description provided for @nearbyCopyFirewallCommand.
  ///
  /// In en, this message translates to:
  /// **'Copy firewall command'**
  String get nearbyCopyFirewallCommand;

  /// No description provided for @nearbyFirewallCommandCopied.
  ///
  /// In en, this message translates to:
  /// **'Firewall command copied to clipboard'**
  String get nearbyFirewallCommandCopied;

  /// No description provided for @nearbyPairingWithPeer.
  ///
  /// In en, this message translates to:
  /// **'Pairing with {peerName} (session #{session})...'**
  String nearbyPairingWithPeer(String peerName, int session);

  /// No description provided for @notifIncomingTitle.
  ///
  /// In en, this message translates to:
  /// **'Incoming from {sender}'**
  String notifIncomingTitle(String sender);

  /// No description provided for @notifIncomingClipboardBody.
  ///
  /// In en, this message translates to:
  /// **'Clipboard drop'**
  String get notifIncomingClipboardBody;

  /// No description provided for @notifIncomingExecutableBody.
  ///
  /// In en, this message translates to:
  /// **'Executable files · {items} ({size}) — review required'**
  String notifIncomingExecutableBody(String items, String size);

  /// No description provided for @notifIncomingWithPolicyBody.
  ///
  /// In en, this message translates to:
  /// **'{items} ({size}) · {policy}'**
  String notifIncomingWithPolicyBody(String items, String size, String policy);

  /// No description provided for @notifSasTitle.
  ///
  /// In en, this message translates to:
  /// **'Verify code with {peer}'**
  String notifSasTitle(String peer);

  /// No description provided for @notifSasKeyChangedTitle.
  ///
  /// In en, this message translates to:
  /// **'Security Alert: {peer} key changed'**
  String notifSasKeyChangedTitle(String peer);

  /// No description provided for @notifSasKeyChangedBody.
  ///
  /// In en, this message translates to:
  /// **'Identity changed — tap Review to verify before trusting.'**
  String get notifSasKeyChangedBody;

  /// No description provided for @notifSasBody.
  ///
  /// In en, this message translates to:
  /// **'PIN: {digits}'**
  String notifSasBody(String digits);

  /// No description provided for @notifSasBodyWithWords.
  ///
  /// In en, this message translates to:
  /// **'PIN: {digits} · {words}'**
  String notifSasBodyWithWords(String digits, String words);

  /// No description provided for @notifActionMatch.
  ///
  /// In en, this message translates to:
  /// **'Match'**
  String get notifActionMatch;

  /// No description provided for @notifActionReject.
  ///
  /// In en, this message translates to:
  /// **'Reject'**
  String get notifActionReject;

  /// No description provided for @notifActionCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy'**
  String get notifActionCopy;

  /// No description provided for @notifActionOpenFile.
  ///
  /// In en, this message translates to:
  /// **'Open File'**
  String get notifActionOpenFile;

  /// No description provided for @notifActionOpenFolder.
  ///
  /// In en, this message translates to:
  /// **'Open Folder'**
  String get notifActionOpenFolder;

  /// No description provided for @notifActionHistory.
  ///
  /// In en, this message translates to:
  /// **'History'**
  String get notifActionHistory;

  /// No description provided for @notifActionAutoAccept.
  ///
  /// In en, this message translates to:
  /// **'Auto-Accept'**
  String get notifActionAutoAccept;

  /// No description provided for @notifActionInspectPartials.
  ///
  /// In en, this message translates to:
  /// **'Partials'**
  String get notifActionInspectPartials;

  /// No description provided for @notifCopiedFromTitle.
  ///
  /// In en, this message translates to:
  /// **'Copied from {sender}'**
  String notifCopiedFromTitle(String sender);

  /// No description provided for @notifClipboardFromTitle.
  ///
  /// In en, this message translates to:
  /// **'Clipboard from {sender}'**
  String notifClipboardFromTitle(String sender);

  /// No description provided for @notifClipboardImageTitle.
  ///
  /// In en, this message translates to:
  /// **'Clipboard image from {sender}'**
  String notifClipboardImageTitle(String sender);

  /// No description provided for @notifClipboardDropTitle.
  ///
  /// In en, this message translates to:
  /// **'Clipboard drop from {sender}'**
  String notifClipboardDropTitle(String sender);

  /// No description provided for @notifDevicePairedTitle.
  ///
  /// In en, this message translates to:
  /// **'Device paired'**
  String get notifDevicePairedTitle;

  /// No description provided for @notifDevicePairedBody.
  ///
  /// In en, this message translates to:
  /// **'{peer} is now trusted.'**
  String notifDevicePairedBody(String peer);

  /// No description provided for @notifReceivedFromTitle.
  ///
  /// In en, this message translates to:
  /// **'Received from {peer}'**
  String notifReceivedFromTitle(String peer);

  /// No description provided for @notifSentToTitle.
  ///
  /// In en, this message translates to:
  /// **'Sent to {peer}'**
  String notifSentToTitle(String peer);

  /// No description provided for @notifTransferFailedTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer failed'**
  String get notifTransferFailedTitle;

  /// No description provided for @notifTransferPausedTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer paused'**
  String get notifTransferPausedTitle;

  /// No description provided for @notifTransferFailedBody.
  ///
  /// In en, this message translates to:
  /// **'{peer} · {reason}'**
  String notifTransferFailedBody(String peer, String reason);

  /// No description provided for @transferSendingTo.
  ///
  /// In en, this message translates to:
  /// **'Sending to {peer}'**
  String transferSendingTo(String peer);

  /// No description provided for @transferReceivingFrom.
  ///
  /// In en, this message translates to:
  /// **'Receiving from {peer}'**
  String transferReceivingFrom(String peer);

  /// No description provided for @transferCancelDeletedSnack.
  ///
  /// In en, this message translates to:
  /// **'Transfer cancelled — partial files deleted.'**
  String get transferCancelDeletedSnack;

  /// No description provided for @transferPausedKeptSnack.
  ///
  /// In en, this message translates to:
  /// **'Transfer paused — partial progress kept for resume.'**
  String get transferPausedKeptSnack;

  /// No description provided for @transferCancelDeleteDialogBody.
  ///
  /// In en, this message translates to:
  /// **'Stop this transfer immediately and delete any partial files to free allocated disk space. Progress cannot be resumed.'**
  String get transferCancelDeleteDialogBody;

  /// No description provided for @transferPauseDialogBody.
  ///
  /// In en, this message translates to:
  /// **'Disconnect this transfer now and keep partial progress on disk so re-sending the same file resumes where it left off.'**
  String get transferPauseDialogBody;

  /// No description provided for @transferStatsCompleted.
  ///
  /// In en, this message translates to:
  /// **'Completed'**
  String get transferStatsCompleted;

  /// No description provided for @transferStatsCancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get transferStatsCancelled;

  /// No description provided for @transferStatsFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed'**
  String get transferStatsFailed;

  /// No description provided for @transferStatsCalculating.
  ///
  /// In en, this message translates to:
  /// **'calculating…'**
  String get transferStatsCalculating;

  /// No description provided for @transferStatsEtaRemaining.
  ///
  /// In en, this message translates to:
  /// **'{mins}m {secs}s remaining'**
  String transferStatsEtaRemaining(int mins, int secs);

  /// No description provided for @transferStatsSummary.
  ///
  /// In en, this message translates to:
  /// **'Avg {avg} · Peak {peak} · {duration}'**
  String transferStatsSummary(String avg, String peak, String duration);

  /// No description provided for @transferFilesProgress.
  ///
  /// In en, this message translates to:
  /// **'{done} / {total} {total, plural, =1{file} other{files}}'**
  String transferFilesProgress(int done, int total);

  /// No description provided for @transferFilesDoneOnly.
  ///
  /// In en, this message translates to:
  /// **'{done, plural, =1{1 file} other{{done} files}}'**
  String transferFilesDoneOnly(int done);

  /// No description provided for @transferSymlinksSkipped.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 symlink skipped} other{{count} symlinks skipped}}'**
  String transferSymlinksSkipped(int count);

  /// No description provided for @transferReviewOffer.
  ///
  /// In en, this message translates to:
  /// **'Review Offer'**
  String get transferReviewOffer;

  /// No description provided for @bannerExecutableReviewRequired.
  ///
  /// In en, this message translates to:
  /// **'Contains executables — review before accepting'**
  String get bannerExecutableReviewRequired;

  /// No description provided for @trustedEditSizeLimit.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get trustedEditSizeLimit;

  /// No description provided for @trustedSizeLimitDialogTitle.
  ///
  /// In en, this message translates to:
  /// **'Auto-Accept Max File Size'**
  String get trustedSizeLimitDialogTitle;

  /// No description provided for @trustedSizeLimitUnlimitedToggle.
  ///
  /// In en, this message translates to:
  /// **'Unlimited (no size cap)'**
  String get trustedSizeLimitUnlimitedToggle;

  /// No description provided for @trustedSizeLimitUnlimitedSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Auto-accept safe transfers of any size from this device'**
  String get trustedSizeLimitUnlimitedSubtitle;

  /// No description provided for @trustedSizeLimitValueLabel.
  ///
  /// In en, this message translates to:
  /// **'Max size'**
  String get trustedSizeLimitValueLabel;

  /// No description provided for @trustedSizeLimitValueHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. 500 or 2.5'**
  String get trustedSizeLimitValueHint;

  /// No description provided for @trustedSizeLimitInvalidError.
  ///
  /// In en, this message translates to:
  /// **'Enter a number greater than 0 (max 10 TB)'**
  String get trustedSizeLimitInvalidError;

  /// No description provided for @trustedSizeLimitQuickPresets.
  ///
  /// In en, this message translates to:
  /// **'Quick presets'**
  String get trustedSizeLimitQuickPresets;

  /// No description provided for @settingsNotificationsTitle.
  ///
  /// In en, this message translates to:
  /// **'Incoming Alerts & Notifications'**
  String get settingsNotificationsTitle;

  /// No description provided for @settingsNotificationsGranted.
  ///
  /// In en, this message translates to:
  /// **'Allowed — alerts for offers, pairing codes, and completed transfers'**
  String get settingsNotificationsGranted;

  /// No description provided for @settingsNotificationsRequired.
  ///
  /// In en, this message translates to:
  /// **'Required on Android 13+ for incoming file offers and progress alerts'**
  String get settingsNotificationsRequired;

  /// No description provided for @clipboardImageCopyAction.
  ///
  /// In en, this message translates to:
  /// **'Copy Image'**
  String get clipboardImageCopyAction;

  /// No description provided for @clipboardImageCopiedSnack.
  ///
  /// In en, this message translates to:
  /// **'Image copied to clipboard.'**
  String get clipboardImageCopiedSnack;

  /// No description provided for @clipboardImageCopyFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not copy image to clipboard.'**
  String get clipboardImageCopyFailed;

  /// No description provided for @clipboardMediaSavedBadge.
  ///
  /// In en, this message translates to:
  /// **'Saved'**
  String get clipboardMediaSavedBadge;

  /// No description provided for @clipboardMediaSavedInDownloads.
  ///
  /// In en, this message translates to:
  /// **'Saved in PeerBolt'**
  String get clipboardMediaSavedInDownloads;

  /// No description provided for @clipboardImageTempCacheNote.
  ///
  /// In en, this message translates to:
  /// **'Cached temporarily — tap Save to keep in PeerBolt.'**
  String get clipboardImageTempCacheNote;

  /// No description provided for @clipboardFileAlreadyInDownloads.
  ///
  /// In en, this message translates to:
  /// **'Saved directly in PeerBolt.'**
  String get clipboardFileAlreadyInDownloads;

  /// No description provided for @clipboardMediaSavedCount.
  ///
  /// In en, this message translates to:
  /// **'Saved {count, plural, =1{1 item} other{{count} items}} to PeerBolt'**
  String clipboardMediaSavedCount(int count);

  /// No description provided for @clipboardMediaReceivedImage.
  ///
  /// In en, this message translates to:
  /// **'Received Clipboard Image'**
  String get clipboardMediaReceivedImage;

  /// No description provided for @clipboardMediaReceivedFiles.
  ///
  /// In en, this message translates to:
  /// **'Received Clipboard Files'**
  String get clipboardMediaReceivedFiles;

  /// No description provided for @clipboardMediaReceivedFile.
  ///
  /// In en, this message translates to:
  /// **'Received Clipboard File'**
  String get clipboardMediaReceivedFile;

  /// No description provided for @notifCopiedImageTitle.
  ///
  /// In en, this message translates to:
  /// **'Copied image from {sender}'**
  String notifCopiedImageTitle(String sender);

  /// No description provided for @transferBadgeFinalizing.
  ///
  /// In en, this message translates to:
  /// **'Saving…'**
  String get transferBadgeFinalizing;

  /// No description provided for @metricNetworkSpeed.
  ///
  /// In en, this message translates to:
  /// **'Network Speed'**
  String get metricNetworkSpeed;

  /// No description provided for @metricTransferSaving.
  ///
  /// In en, this message translates to:
  /// **'Transfer / Saving'**
  String get metricTransferSaving;

  /// No description provided for @settingsDevicePeerIdTitle.
  ///
  /// In en, this message translates to:
  /// **'Device Peer ID'**
  String get settingsDevicePeerIdTitle;

  /// No description provided for @settingsCopyPeerIdTooltip.
  ///
  /// In en, this message translates to:
  /// **'Copy Device Peer ID'**
  String get settingsCopyPeerIdTooltip;

  /// No description provided for @settingsCopiedPeerId.
  ///
  /// In en, this message translates to:
  /// **'Copied Device Peer ID ({shortId})'**
  String settingsCopiedPeerId(String shortId);

  /// No description provided for @startupKeyringErrorTitle.
  ///
  /// In en, this message translates to:
  /// **'Secure Keyring Required'**
  String get startupKeyringErrorTitle;

  /// No description provided for @startupEngineErrorTitle.
  ///
  /// In en, this message translates to:
  /// **'Engine Startup Failed'**
  String get startupEngineErrorTitle;

  /// No description provided for @startupKeyringHelpLinux.
  ///
  /// In en, this message translates to:
  /// **'Unlock your desktop keyring (GNOME Keyring or KDE KWallet) and ensure org.freedesktop.secrets (libsecret-1) is available, then tap Retry.'**
  String get startupKeyringHelpLinux;

  /// No description provided for @startupKeyringHelpMacOS.
  ///
  /// In en, this message translates to:
  /// **'Allow PeerBolt to access your macOS Keychain to unlock this device\'s identity key, then tap Retry.'**
  String get startupKeyringHelpMacOS;

  /// No description provided for @startupKeyringHelpGeneric.
  ///
  /// In en, this message translates to:
  /// **'Unlock your OS secure keystore so PeerBolt can protect this device\'s identity key without falling back to plaintext, then tap Retry.'**
  String get startupKeyringHelpGeneric;

  /// No description provided for @startupRetryAction.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get startupRetryAction;

  /// No description provided for @startupKeyringMismatchHelp.
  ///
  /// In en, this message translates to:
  /// **'This device\'s saved identity key no longer matches the OS secure keystore (for example after a reinstall, restore, or key reset). Tapping Retry won\'t recover it — tap Reset Device Identity to create a new key. Downloaded files, history, and settings stay intact, but paired devices will need to re-pair.'**
  String get startupKeyringMismatchHelp;

  /// No description provided for @startupKeyringAuthHelp.
  ///
  /// In en, this message translates to:
  /// **'Unlock your device with your PIN, password, pattern, or fingerprint, then tap Retry.'**
  String get startupKeyringAuthHelp;

  /// No description provided for @startupKeyringVersionHelp.
  ///
  /// In en, this message translates to:
  /// **'This device\'s saved identity key uses a newer format than this app version supports. Update PeerBolt and tap Retry.'**
  String get startupKeyringVersionHelp;

  /// No description provided for @startupResetIdentityAction.
  ///
  /// In en, this message translates to:
  /// **'Reset Device Identity'**
  String get startupResetIdentityAction;

  /// No description provided for @startupResetIdentityDialogTitle.
  ///
  /// In en, this message translates to:
  /// **'Reset device identity?'**
  String get startupResetIdentityDialogTitle;

  /// No description provided for @startupResetIdentityDialogBody.
  ///
  /// In en, this message translates to:
  /// **'PeerBolt will delete the unreadable identity key file and generate a new cryptographic identity. Your received files, transfer history, and settings will stay intact, but previously paired devices will ask you to re-verify or re-pair.'**
  String get startupResetIdentityDialogBody;

  /// No description provided for @startupResetIdentityConfirm.
  ///
  /// In en, this message translates to:
  /// **'Reset Identity'**
  String get startupResetIdentityConfirm;

  /// No description provided for @errTrustedOnlyTitle.
  ///
  /// In en, this message translates to:
  /// **'Blocked by Trusted Only'**
  String get errTrustedOnlyTitle;

  /// No description provided for @errTrustedOnlyBody.
  ///
  /// In en, this message translates to:
  /// **'The other device only accepts transfers from trusted devices. Switch it to Everyone or scan its QR code to pair first.'**
  String get errTrustedOnlyBody;

  /// No description provided for @errHiddenTitle.
  ///
  /// In en, this message translates to:
  /// **'Device Is Hidden'**
  String get errHiddenTitle;

  /// No description provided for @errHiddenBody.
  ///
  /// In en, this message translates to:
  /// **'The other device\'s visibility is turned off. Switch it to Everyone or Trusted Only to connect.'**
  String get errHiddenBody;

  /// No description provided for @errBlockedTitle.
  ///
  /// In en, this message translates to:
  /// **'Device Blocked'**
  String get errBlockedTitle;

  /// No description provided for @errBlockedBody.
  ///
  /// In en, this message translates to:
  /// **'Connections from this device are blocked. Unblock it in Trusted Devices if you want to connect.'**
  String get errBlockedBody;

  /// No description provided for @errSasCancelledTitle.
  ///
  /// In en, this message translates to:
  /// **'Verification Cancelled'**
  String get errSasCancelledTitle;

  /// No description provided for @errSasCancelledBody.
  ///
  /// In en, this message translates to:
  /// **'The security code wasn\'t confirmed in time or was declined. Try again and confirm the 6-digit code on both screens.'**
  String get errSasCancelledBody;

  /// No description provided for @errConnectionDeclinedTitle.
  ///
  /// In en, this message translates to:
  /// **'Connection Declined'**
  String get errConnectionDeclinedTitle;

  /// No description provided for @errConnectionDeclinedBody.
  ///
  /// In en, this message translates to:
  /// **'The other device closed the connection before pairing finished. If it is set to Trusted Only or Hidden, switch it to Everyone or scan its QR code.'**
  String get errConnectionDeclinedBody;

  /// No description provided for @errQrInvalidTitle.
  ///
  /// In en, this message translates to:
  /// **'QR Code Expired or Invalid'**
  String get errQrInvalidTitle;

  /// No description provided for @errQrInvalidBody.
  ///
  /// In en, this message translates to:
  /// **'This pairing QR code has expired or was already used. Open Show Pairing QR on the other device for a fresh code.'**
  String get errQrInvalidBody;

  /// No description provided for @errKeyChangedTitle.
  ///
  /// In en, this message translates to:
  /// **'Device Identity Changed'**
  String get errKeyChangedTitle;

  /// No description provided for @errKeyChangedBody.
  ///
  /// In en, this message translates to:
  /// **'This device\'s security key changed (for example, after reinstalling PeerBolt). Verify the security code again before trusting it.'**
  String get errKeyChangedBody;

  /// No description provided for @errAuthFailedTitle.
  ///
  /// In en, this message translates to:
  /// **'Security Check Failed'**
  String get errAuthFailedTitle;

  /// No description provided for @errAuthFailedBody.
  ///
  /// In en, this message translates to:
  /// **'Could not verify the encrypted connection. Check that the other device allows connections and try pairing again.'**
  String get errAuthFailedBody;

  /// No description provided for @errUnreachableTitle.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t Reach Device'**
  String get errUnreachableTitle;

  /// No description provided for @errUnreachableBody.
  ///
  /// In en, this message translates to:
  /// **'Make sure PeerBolt is open on both devices, both are on the same Wi-Fi or cable, and no firewall or guest-Wi-Fi isolation is blocking the connection.'**
  String get errUnreachableBody;

  /// No description provided for @errConnectionDroppedTitle.
  ///
  /// In en, this message translates to:
  /// **'Connection Interrupted'**
  String get errConnectionDroppedTitle;

  /// No description provided for @errConnectionDroppedBody.
  ///
  /// In en, this message translates to:
  /// **'The network connection dropped before finishing. Keep both devices on the same network and send again — completed parts resume automatically.'**
  String get errConnectionDroppedBody;

  /// No description provided for @errTimeoutTitle.
  ///
  /// In en, this message translates to:
  /// **'Connection Timed Out'**
  String get errTimeoutTitle;

  /// No description provided for @errTimeoutBody.
  ///
  /// In en, this message translates to:
  /// **'The other device stopped responding. Check Wi-Fi signal or keep the screen awake, then retry.'**
  String get errTimeoutBody;

  /// No description provided for @errProtocolTitle.
  ///
  /// In en, this message translates to:
  /// **'Unexpected Transfer Error'**
  String get errProtocolTitle;

  /// No description provided for @errProtocolBody.
  ///
  /// In en, this message translates to:
  /// **'Received unexpected data from the other device. Make sure both devices are running the same version of PeerBolt and try again.'**
  String get errProtocolBody;

  /// No description provided for @errUpdateRequiredTitle.
  ///
  /// In en, this message translates to:
  /// **'Update Required'**
  String get errUpdateRequiredTitle;

  /// No description provided for @errUpdateRequiredBody.
  ///
  /// In en, this message translates to:
  /// **'The other device uses an incompatible protocol version. Update the older app to connect.'**
  String get errUpdateRequiredBody;

  /// No description provided for @errDeclinedTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer Declined'**
  String get errDeclinedTitle;

  /// No description provided for @errDeclinedBody.
  ///
  /// In en, this message translates to:
  /// **'The other person declined the incoming transfer.'**
  String get errDeclinedBody;

  /// No description provided for @errBusyTitle.
  ///
  /// In en, this message translates to:
  /// **'Device Is Busy'**
  String get errBusyTitle;

  /// No description provided for @errBusyBody.
  ///
  /// In en, this message translates to:
  /// **'The other device is handling another transfer right now. Wait a moment and try again.'**
  String get errBusyBody;

  /// No description provided for @errNoSpaceTitle.
  ///
  /// In en, this message translates to:
  /// **'Not Enough Storage'**
  String get errNoSpaceTitle;

  /// No description provided for @errNoSpaceBody.
  ///
  /// In en, this message translates to:
  /// **'The receiving drive doesn\'t have enough free space. Free up space or pick another folder in Settings.'**
  String get errNoSpaceBody;

  /// No description provided for @errInvalidPathTitle.
  ///
  /// In en, this message translates to:
  /// **'Unsupported File Name'**
  String get errInvalidPathTitle;

  /// No description provided for @errInvalidPathBody.
  ///
  /// In en, this message translates to:
  /// **'A file name or folder path isn\'t allowed on the receiving device. Rename it and try again.'**
  String get errInvalidPathBody;

  /// No description provided for @errLimitExceededTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer Limit Exceeded'**
  String get errLimitExceededTitle;

  /// No description provided for @errLimitExceededBody.
  ///
  /// In en, this message translates to:
  /// **'This transfer exceeded a safety size or folder-depth limit. Try sending fewer items at once.'**
  String get errLimitExceededBody;

  /// No description provided for @errIntegrityFailedTitle.
  ///
  /// In en, this message translates to:
  /// **'File Verification Failed'**
  String get errIntegrityFailedTitle;

  /// No description provided for @errIntegrityFailedBody.
  ///
  /// In en, this message translates to:
  /// **'Part of the transfer didn\'t match its security checksum. Send the file again to re-verify it.'**
  String get errIntegrityFailedBody;

  /// No description provided for @errStorageIoTitle.
  ///
  /// In en, this message translates to:
  /// **'Storage Access Error'**
  String get errStorageIoTitle;

  /// No description provided for @errStorageIoBody.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read or save files in the selected folder. Check folder permissions or choose a different download folder in Settings.'**
  String get errStorageIoBody;

  /// No description provided for @errCancelledTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer Cancelled'**
  String get errCancelledTitle;

  /// No description provided for @errCancelledBody.
  ///
  /// In en, this message translates to:
  /// **'The transfer was cancelled before finishing.'**
  String get errCancelledBody;

  /// No description provided for @errSourceModifiedTitle.
  ///
  /// In en, this message translates to:
  /// **'File Changed While Sending'**
  String get errSourceModifiedTitle;

  /// No description provided for @errSourceModifiedBody.
  ///
  /// In en, this message translates to:
  /// **'A file was modified or moved while being sent. Make sure it isn\'t being edited and send again.'**
  String get errSourceModifiedBody;

  /// No description provided for @errFsLimitTitle.
  ///
  /// In en, this message translates to:
  /// **'Drive File-Size Limit'**
  String get errFsLimitTitle;

  /// No description provided for @errFsLimitBody.
  ///
  /// In en, this message translates to:
  /// **'A file exceeds the destination drive\'s limit (for example, 4 GB max on FAT32). Choose a different drive or folder.'**
  String get errFsLimitBody;

  /// No description provided for @errUnknownWireTitle.
  ///
  /// In en, this message translates to:
  /// **'Unsupported Error (0x{hex})'**
  String errUnknownWireTitle(String hex);

  /// No description provided for @errUnknownWireBody.
  ///
  /// In en, this message translates to:
  /// **'The other device reported a newer error code (0x{hex}). Update the app if this keeps happening.'**
  String errUnknownWireBody(String hex);

  /// No description provided for @errGenericTitle.
  ///
  /// In en, this message translates to:
  /// **'Transfer Failed'**
  String get errGenericTitle;

  /// No description provided for @errGenericBody.
  ///
  /// In en, this message translates to:
  /// **'Something went wrong during the transfer. Check that both devices are connected and try again.'**
  String get errGenericBody;

  /// No description provided for @settingsAppearanceTitle.
  ///
  /// In en, this message translates to:
  /// **'Appearance'**
  String get settingsAppearanceTitle;

  /// No description provided for @settingsAppearanceSystem.
  ///
  /// In en, this message translates to:
  /// **'System Default'**
  String get settingsAppearanceSystem;

  /// No description provided for @settingsAppearanceLight.
  ///
  /// In en, this message translates to:
  /// **'Light'**
  String get settingsAppearanceLight;

  /// No description provided for @settingsAppearanceDark.
  ///
  /// In en, this message translates to:
  /// **'Dark'**
  String get settingsAppearanceDark;

  /// No description provided for @settingsAppearanceSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Choose a visual theme and surface style'**
  String get settingsAppearanceSubtitle;

  /// No description provided for @themePresetSystem.
  ///
  /// In en, this message translates to:
  /// **'System Auto'**
  String get themePresetSystem;

  /// No description provided for @themePresetLight.
  ///
  /// In en, this message translates to:
  /// **'Electric Day'**
  String get themePresetLight;

  /// No description provided for @themePresetDark.
  ///
  /// In en, this message translates to:
  /// **'Midnight Slate'**
  String get themePresetDark;

  /// No description provided for @themePresetLiquidPrism.
  ///
  /// In en, this message translates to:
  /// **'Liquid Prism'**
  String get themePresetLiquidPrism;

  /// No description provided for @themePresetAuroraFrost.
  ///
  /// In en, this message translates to:
  /// **'Aurora Frost'**
  String get themePresetAuroraFrost;

  /// No description provided for @themePresetFrutigerAero.
  ///
  /// In en, this message translates to:
  /// **'Frutiger Aero'**
  String get themePresetFrutigerAero;

  /// No description provided for @themePresetHoloChrome.
  ///
  /// In en, this message translates to:
  /// **'Holo Chrome'**
  String get themePresetHoloChrome;

  /// No description provided for @themePresetSynthwaveVolt.
  ///
  /// In en, this message translates to:
  /// **'Synthwave Volt'**
  String get themePresetSynthwaveVolt;

  /// No description provided for @themePresetBioAbyss.
  ///
  /// In en, this message translates to:
  /// **'Bio Abyss'**
  String get themePresetBioAbyss;

  /// No description provided for @themePresetSunsetClay.
  ///
  /// In en, this message translates to:
  /// **'Sunset Clay'**
  String get themePresetSunsetClay;

  /// No description provided for @themePresetPopBrutalist.
  ///
  /// In en, this message translates to:
  /// **'Pop Brutalist'**
  String get themePresetPopBrutalist;

  /// No description provided for @themePresetLavenderSoft.
  ///
  /// In en, this message translates to:
  /// **'Lavender Soft'**
  String get themePresetLavenderSoft;

  /// No description provided for @themeStyleAdaptive.
  ///
  /// In en, this message translates to:
  /// **'Adaptive'**
  String get themeStyleAdaptive;

  /// No description provided for @themeStyleClean.
  ///
  /// In en, this message translates to:
  /// **'Clean M3'**
  String get themeStyleClean;

  /// No description provided for @themeStyleLiquidGlass.
  ///
  /// In en, this message translates to:
  /// **'Liquid Glass'**
  String get themeStyleLiquidGlass;

  /// No description provided for @themeStyleGlassmorphism.
  ///
  /// In en, this message translates to:
  /// **'Glassmorphism'**
  String get themeStyleGlassmorphism;

  /// No description provided for @themeStyleGlossyAqua.
  ///
  /// In en, this message translates to:
  /// **'Glossy Aqua'**
  String get themeStyleGlossyAqua;

  /// No description provided for @themeStyleIridescent.
  ///
  /// In en, this message translates to:
  /// **'Iridescent'**
  String get themeStyleIridescent;

  /// No description provided for @themeStyleNeonBloom.
  ///
  /// In en, this message translates to:
  /// **'Neon Bloom'**
  String get themeStyleNeonBloom;

  /// No description provided for @themeStyleBioGlass.
  ///
  /// In en, this message translates to:
  /// **'Bio Glass'**
  String get themeStyleBioGlass;

  /// No description provided for @themeStyleClaymorphism.
  ///
  /// In en, this message translates to:
  /// **'Claymorphism'**
  String get themeStyleClaymorphism;

  /// No description provided for @themeStyleNeoBrutalist.
  ///
  /// In en, this message translates to:
  /// **'Neo-Brutalism'**
  String get themeStyleNeoBrutalist;

  /// No description provided for @themeStyleNeumorphism.
  ///
  /// In en, this message translates to:
  /// **'Neumorphism'**
  String get themeStyleNeumorphism;
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['en', 'hi'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en':
      return AppLocalizationsEn();
    case 'hi':
      return AppLocalizationsHi();
  }

  throw FlutterError(
      'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
      'an issue with the localizations generation tool. Please file an issue '
      'on GitHub with a reproducible sample app and the gen-l10n configuration '
      'that was used.');
}
