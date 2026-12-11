// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Hindi (`hi`).
class AppLocalizationsHi extends AppLocalizations {
  AppLocalizationsHi([String locale = 'hi']) : super(locale);

  @override
  String get navNearby => 'आसपास';

  @override
  String get navTransfers => 'ट्रांसफर';

  @override
  String get navTrusted => 'विश्वसनीय';

  @override
  String get navSettings => 'सेटिंग्स';

  @override
  String get actionCancel => 'रद्द करें';

  @override
  String get actionSave => 'सहेजें';

  @override
  String get actionClose => 'बंद करें';

  @override
  String get actionNext => 'आगे';

  @override
  String get actionBack => 'पीछे';

  @override
  String get actionSkipForNow => 'अभी छोड़ें';

  @override
  String get actionStartSending => 'भेजना शुरू करें';

  @override
  String get actionAccept => 'स्वीकार करें';

  @override
  String get actionDecline => 'अस्वीकार करें';

  @override
  String get actionUpdate => 'अपडेट करें';

  @override
  String get actionLater => 'बाद में';

  @override
  String get actionReview => 'समीक्षा करें';

  @override
  String get actionDismiss => 'हटाएं';

  @override
  String get actionOk => 'ठीक है';

  @override
  String get actionCopyLink => 'लिंक कॉपी करें';

  @override
  String get actionOpen => 'खोलें';

  @override
  String get dragDropTitle => 'शेयर करने के लिए फ़ाइलें या फ़ोल्डर छोड़ें';

  @override
  String get dragDropSubtitle => 'आसपास का डिवाइस चुनने के लिए कहीं भी छोड़ें';

  @override
  String statsPromptTitle(String appName) {
    return '$appName को बेहतर बनाने में मदद करें (वैकल्पिक)';
  }

  @override
  String get statsPromptBody =>
      'डिफ़ॉल्ट रूप से ऑफ़लाइन-फ़र्स्ट P2P। वैकल्पिक अनाम आंकड़े केवल सामान्य मेट्रिक्स (ऐप वर्ज़न, OS, ट्रांसपोर्ट प्रकार, त्रुटि कोड, आकार/गति श्रेणी) भेजते हैं — फ़ाइल नाम, IP, SSID या डिवाइस ID कभी नहीं।';

  @override
  String get statsPromptNoThanks => 'नहीं, धन्यवाद';

  @override
  String get statsPromptEnable => 'अनाम आंकड़े चालू करें';

  @override
  String stalePartialsBanner(int count, String size) {
    return '7 दिनों से अधिक पुराने $count अधूरे ट्रांसफर ($size)';
  }

  @override
  String get incomingKindClipboard => 'क्लिपबोर्ड';

  @override
  String get incomingKindFiles => 'इनकमिंग';

  @override
  String incomingFromSender(String kind, String senderName) {
    return '$senderName से $kind';
  }

  @override
  String itemsAndSize(int count, String size) {
    return '$count आइटम · $size';
  }

  @override
  String quickSetupTitle(int step, int total) {
    return 'त्वरित सेटअप ($step/$total)';
  }

  @override
  String onboardingWelcomeTitle(String appName) {
    return '$appName में आपका स्वागत है';
  }

  @override
  String get onboardingWelcomeBody =>
      'अपने डिवाइस के बीच सीधे तेज़, एंड-टू-एंड एन्क्रिप्टेड लोकल फ़ाइल शेयरिंग — बिना क्लाउड, बिना अकाउंट और बिना केबल के।';

  @override
  String get onboardingDeviceNameLabel => 'इस डिवाइस का नाम';

  @override
  String get onboardingDeviceNameHelper =>
      'आपके लोकल नेटवर्क पर आसपास के डिवाइस को दिखाया जाएगा';

  @override
  String get onboardingCameraPrivacyNote =>
      'गोपनीयता पहले: कैमरा अनुमति पहले नहीं मांगी जाती — केवल QR स्कैन टैप करने पर ही।';

  @override
  String get onboardingNotificationsTitle => 'सूचनाएं';

  @override
  String get onboardingNotificationsBody =>
      'सूचनाओं की अनुमति दें ताकि आपको इनकमिंग ट्रांसफर अनुरोध, पेयरिंग सत्यापन कोड और लाइव बैकग्राउंड ट्रांसफर प्रगति दिखाई दे।';

  @override
  String get onboardingNotificationsWhyTitle =>
      'Android को इसकी आवश्यकता क्यों है';

  @override
  String get onboardingNotificationsWhyBody =>
      '• नोटिफ़िकेशन शेड से सीधे इनकमिंग ट्रांसफर स्वीकार या अस्वीकार करें।\n• ऐप बदलने या स्क्रीन लॉक करने पर बड़े फ़ोरग्राउंड ट्रांसफर जारी रखता है।';

  @override
  String get onboardingNotificationsAllow => 'सूचनाओं की अनुमति दें';

  @override
  String get onboardingNotificationsEnabled => 'सूचनाएं सक्षम हैं';

  @override
  String get onboardingStatusAllowed => 'अनुमत';

  @override
  String get onboardingStatusNotAllowed => 'अनुमत नहीं';

  @override
  String get onboardingStorageTitle => 'स्टोरेज और रिसीव फ़ोल्डर';

  @override
  String get onboardingStorageAndroidBody =>
      'स्टोरेज अनुमति दें ताकि प्राप्त फ़ाइलें सीधे Downloads/StraightSend में सहेजी जाएं और फ़ाइल्स व गैलरी में तुरंत दिखें। छोड़ने पर फ़ाइलें सुरक्षित रूप से ऐप स्टोरेज में सहेजी जाएंगी।';

  @override
  String get onboardingStorageDesktopBody =>
      'आने वाली फ़ाइलें नीचे दिए फ़ोल्डर में सहेजी जाती हैं। डिफ़ॉल्ट रखें या अभी दूसरा फ़ोल्डर चुनें।';

  @override
  String get onboardingCurrentReceiveFolder => 'वर्तमान रिसीव फ़ोल्डर';

  @override
  String get onboardingStatusPublicDownloads => 'पब्लिक डाउनलोड्स';

  @override
  String get onboardingStatusAppFallback => 'ऐप फ़ॉलबैक';

  @override
  String get onboardingStorageAllow => 'पब्लिक डाउनलोड्स की अनुमति दें';

  @override
  String get onboardingStorageReady => 'पब्लिक डाउनलोड्स तैयार है';

  @override
  String get onboardingChooseFolder => 'फ़ोल्डर चुनें…';

  @override
  String get onboardingNetworkAndroidTitle => 'लोकल नेटवर्क और बैटरी';

  @override
  String get onboardingNetworkDesktopTitle => 'लोकल नेटवर्क तैयार है';

  @override
  String get onboardingNearbyWifiTitle => 'नज़दीकी वाई-फ़ाई और लोकल खोज';

  @override
  String get onboardingNearbyWifiBody =>
      'केवल आसपास के डिवाइस खोजने, वाई-फ़ाई बैंड स्पीड पढ़ने और ऑफ़लाइन डायरेक्ट QR हॉटस्पॉट बनाने के लिए उपयोग किया जाता है — GPS ट्रैकिंग के लिए कभी नहीं।';

  @override
  String get onboardingNearbyWifiAllow => 'नज़दीकी वाई-फ़ाई की अनुमति दें';

  @override
  String get onboardingNearbyWifiEnabled => 'नज़दीकी वाई-फ़ाई सक्षम है';

  @override
  String get onboardingStatusRecommended => 'अनुशंसित';

  @override
  String get onboardingBatteryTitle => 'बैकग्राउंड और बैटरी (वैकल्पिक)';

  @override
  String get onboardingStatusUnrestricted => 'अप्रतिबंधित';

  @override
  String get onboardingStatusStandard => 'सामान्य';

  @override
  String get onboardingOpenBatterySettings => 'बैटरी सेटिंग्स खोलें';

  @override
  String get onboardingLanFirewallTitle => 'LAN खोज और फ़ायरवॉल पोर्ट';

  @override
  String onboardingLanFirewallSummary(String appName) {
    return '$appName mDNS (UDP 5353) और LAN बीकन (UDP 41318) के माध्यम से आसपास के डिवाइस खोजता है और TCP 41330–41349 पर ट्रांसफर करता है।';
  }

  @override
  String get onboardingAllowWindowsFirewall =>
      'Windows फ़ायरवॉल नियम अनुमत करें';

  @override
  String get onboardingWindowsFirewallChecked => 'Windows फ़ायरवॉल जांचा गया';

  @override
  String get onboardingLinuxFirewallIntro =>
      'यदि आपका Linux डिस्ट्रो UFW या firewalld चलाता है, तो नीचे दिया गया कमांड कॉपी करें:';

  @override
  String get onboardingMacosLocalNetworkTip =>
      'पहली खोज पर macOS द्वारा लोकल नेटवर्क अनुमति मांगने पर Allow चुनें ताकि आसपास के फ़ोन और कंप्यूटर अपने-आप दिखें।';

  @override
  String copiedToolCommand(String toolName) {
    return '$toolName कमांड कॉपी किया गया';
  }

  @override
  String get settingsTitle => 'सेटिंग्स और डायग्नोस्टिक्स';

  @override
  String get settingsLanguageTitle => 'भाषा';

  @override
  String get settingsLanguageSystem => 'सिस्टम डिफ़ॉल्ट';

  @override
  String get settingsLanguageEnglish => 'English';

  @override
  String get settingsLanguageHindi => 'हिन्दी (Hindi)';

  @override
  String get settingsSetupWizardTitle => 'सेटअप और अनुमति विज़ार्ड';

  @override
  String get settingsSetupWizardSubtitle =>
      'सूचनाएं, रिसीव फ़ोल्डर, लोकल नेटवर्क और बैटरी सुझाव देखें';

  @override
  String get settingsPrivacyPolicyTitle => 'गोपनीयता नीति';

  @override
  String get settingsShareAppLinkTitle => 'ऐप लिंक शेयर करें';

  @override
  String get settingsOpenSourceLicensesTitle => 'ओपन-सोर्स लाइसेंस';

  @override
  String get settingsExportDiagnostics => 'डायग्नोस्टिक्स एक्सपोर्ट करें';

  @override
  String get settingsReportIssue => 'समस्या रिपोर्ट करें';

  @override
  String get nearbyTitle => 'आसपास के डिवाइस';

  @override
  String get trustedTitle => 'विश्वसनीय डिवाइस';

  @override
  String get activityTitle => 'ट्रांसफर और गतिविधि';

  @override
  String get sasVerifyTitle => 'सुरक्षा कोड सत्यापित करें';

  @override
  String get sasConfirmMatch => 'कोड मेल खाते हैं';

  @override
  String get sasReject => 'अस्वीकार करें';

  @override
  String get actionMoreActions => 'अधिक विकल्प';

  @override
  String get actionSend => 'भेजें';

  @override
  String get actionSendFolder => 'फ़ोल्डर भेजें';

  @override
  String get actionPairDevice => 'डिवाइस पेयर करें';

  @override
  String get actionTestLinkSpeed => 'लिंक स्पीड जांचें';

  @override
  String get actionPasteClipboard => 'क्लिपबोर्ड पेस्ट करें';

  @override
  String get actionQuickText => 'त्वरित टेक्स्ट';

  @override
  String get actionScanPairingQr => 'पेयरिंग QR स्कैन करें';

  @override
  String get actionShowPairingQr => 'पेयरिंग QR दिखाएं';

  @override
  String get actionConnectToIp => 'IP से कनेक्ट करें';

  @override
  String get actionBlock => 'ब्लॉक करें';

  @override
  String get actionRefresh => 'रीफ़्रेश करें';

  @override
  String get peerTrustedBadge => 'विश्वसनीय';

  @override
  String get peerNearbyLabel => 'नज़दीकी डिवाइस';

  @override
  String get transferCompleteTitle => 'ट्रांसफर पूरा हुआ';

  @override
  String get transferCancelledTitle => 'ट्रांसफर रद्द हुआ';

  @override
  String get transferFailedTitle => 'ट्रांसफर विफल हुआ';

  @override
  String get transferConnectingTitle => 'कनेक्ट हो रहा है…';

  @override
  String get transferHandshakingTitle => 'कनेक्शन सुरक्षित किया जा रहा है…';

  @override
  String get transferVerifyingSasTitle => 'सुरक्षा कोड सत्यापित हो रहा है…';

  @override
  String get transferWaitingYourApproval => 'आपकी स्वीकृति की प्रतीक्षा…';

  @override
  String get transferWaitingReceiver => 'रिसीवर की प्रतीक्षा…';

  @override
  String get transferPreparingFiles => 'फ़ाइलें तैयार की जा रही हैं…';

  @override
  String get transferReconnectingTitle => 'पुनः कनेक्ट हो रहा है…';

  @override
  String transferReconnectingAttempt(int attempt) {
    return 'पुनः कनेक्ट हो रहा है (प्रयास #$attempt)…';
  }

  @override
  String get transferVerifyingIntegrity => 'फ़ाइल अखंडता जांची जा रही है…';

  @override
  String get transferPausedTitle => 'ट्रांसफर रुका हुआ है';

  @override
  String get transferStreamingTitle => 'ट्रांसफर जारी है…';

  @override
  String get transferBadgeDone => 'पूर्ण';

  @override
  String get transferBadgeCancelled => 'रद्द';

  @override
  String get transferBadgeFailed => 'विफल';

  @override
  String get transferPauseDisconnect => 'रोकें / डिस्कनेक्ट';

  @override
  String get transferCancelDelete => 'रद्द करें और हटाएं';

  @override
  String get transferKeepTransferring => 'ट्रांसफर जारी रखें';

  @override
  String get transferPauseKeepPartial => 'रोकें और आंशिक रखें';

  @override
  String get transferCancelDeleteDialogTitle => 'ट्रांसफर रद्द करके हटाएं?';

  @override
  String get transferPauseDialogTitle => 'रोकें और डिस्कनेक्ट करें?';

  @override
  String get semanticsTransferProgressCard => 'सक्रिय ट्रांसफर प्रगति';

  @override
  String get sasReverifyTitle => 'बदली हुई पहचान पुनः सत्यापित करें';

  @override
  String get sasVerifyConnectionTitle => 'कनेक्शन सुरक्षा सत्यापित करें';

  @override
  String get sasDoesNotMatchBlock => 'मेल नहीं खाता (10m ब्लॉक)';

  @override
  String get sasTrustNewIdentity => 'नई पहचान पर भरोसा करें';

  @override
  String get sasCodesMatchVerify => 'कोड मेल खाते हैं (सत्यापित करें)';

  @override
  String get offerIfFileExists => 'यदि फ़ाइल मौजूद हो:';

  @override
  String get tabHistory => 'इतिहास';

  @override
  String get tabReceived => 'प्राप्त';

  @override
  String get tabPartials => 'अधूरे';
}
