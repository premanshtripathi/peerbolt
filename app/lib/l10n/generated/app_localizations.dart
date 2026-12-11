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
  /// **'Grant storage access so received files save directly to Downloads/StraightSend and appear immediately in Files & Gallery. If you skip this, files still save safely in app storage.'**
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
  /// **'Public Downloads'**
  String get onboardingStatusPublicDownloads;

  /// No description provided for @onboardingStatusAppFallback.
  ///
  /// In en, this message translates to:
  /// **'App Fallback'**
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
