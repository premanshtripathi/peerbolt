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
      'फ़ाइलों को सहेजने, ओवरराइट करने और सूचीबद्ध करने के लिए एक रिसीव फ़ोल्डर चुनें। Android मुख्य स्टोरेज या मुख्य Download फ़ोल्डर चुनने की अनुमति नहीं देता — Download/PeerBolt जैसा कोई सब-फ़ोल्डर चुनें (आवश्यक हो तो नया बनाएं)।';

  @override
  String get onboardingStorageDesktopBody =>
      'आने वाली फ़ाइलें नीचे दिए फ़ोल्डर में सहेजी जाती हैं। डिफ़ॉल्ट रखें या अभी दूसरा फ़ोल्डर चुनें।';

  @override
  String get onboardingCurrentReceiveFolder => 'वर्तमान रिसीव फ़ोल्डर';

  @override
  String get onboardingStatusPublicDownloads => 'फ़ोल्डर तैयार';

  @override
  String get onboardingStatusAppFallback => 'आवश्यक';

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

  @override
  String get qrScanTitle => 'पेयरिंग QR स्कैन करें';

  @override
  String get qrToggleFlashlight => 'फ्लैशलाइट चालू/बंद करें';

  @override
  String get qrSwitchCamera => 'कैमरा बदलें';

  @override
  String get qrCameraPermissionRequired =>
      'पेयरिंग QR कोड स्कैन करने के लिए कैमरा अनुमति आवश्यक है।';

  @override
  String qrCameraError(String code) {
    return 'कैमरा त्रुटि: $code';
  }

  @override
  String get qrRetryCamera => 'कैमरा पुनः प्रयास करें';

  @override
  String get qrPointCameraHint => 'कैमरे को PeerBolt पेयरिंग QR कोड की ओर रखें';

  @override
  String get trustLevelTrusted => 'विश्वसनीय';

  @override
  String get trustLevelVerified => 'सत्यापित';

  @override
  String get trustLevelBlocked => 'ब्लॉक किया गया';

  @override
  String get trustLevelUnverified => 'असत्यापित';

  @override
  String get trustedEmptyTitle =>
      'अभी तक कोई पेयर या विश्वसनीय डिवाइस नहीं है।';

  @override
  String get trustedEmptyBody =>
      'एक बार QR कोड या SAS PIN से पेयर करें, फिर अपने डिवाइसों के बीच 1-टैप ट्रांसफर के लिए यहाँ ऑटो-एक्सेप्ट चालू करें।';

  @override
  String get trustedAutoAcceptBanner =>
      'ऑटो-एक्सेप्ट बिना ऑफर पॉपअप के प्रत्येक डिवाइस की निर्धारित आकार सीमा तक सुरक्षित ट्रांसफर शुरू कर देता है। निष्पादन योग्य फ़ाइलें और स्क्रिप्ट हमेशा पहले अनुमति माँगती हैं।';

  @override
  String trustedLastSeen(String time, String id) {
    return 'आखिरी बार देखा गया: $time • ID $id';
  }

  @override
  String get trustedUnblockAction => 'अनब्लॉक करें (सत्यापित सेट करें)';

  @override
  String get trustedBlockAction => 'डिवाइस ब्लॉक करें';

  @override
  String get trustedForgetAction => 'डिवाइस हटाएँ';

  @override
  String get trustedDeviceLabel => 'विश्वसनीय डिवाइस';

  @override
  String get trustedDeviceSubtitle =>
      'केवल विश्वसनीय मोड में दिखता है और ऑटो-एक्सेप्ट नियम सक्षम करता है';

  @override
  String get trustedAutoAcceptFilesTitle =>
      'फ़ाइलें और फ़ोल्डर स्वतः स्वीकार करें';

  @override
  String get trustedAutoAcceptFilesSubtitle =>
      'ऑफर पॉपअप के बिना नीचे दी गई सीमा तक सुरक्षित फ़ाइलें सहेजें';

  @override
  String get trustedAutoAcceptMaxSize => 'स्वतः स्वीकार अधिकतम आकार';

  @override
  String get trustedUnlimited => 'असीमित';

  @override
  String get trustedAutoAcceptClipboardTitle =>
      'क्लिपबोर्ड ड्रॉप स्वतः स्वीकार करें';

  @override
  String get trustedAutoAcceptClipboardSubtitle =>
      'टेक्स्ट, लिंक और स्क्रीनशॉट को निजी स्टेजिंग में स्वीकार करें';

  @override
  String get trustedAutoCopyClipboardTitle =>
      'प्राप्त क्लिपबोर्ड स्वतः कॉपी करें';

  @override
  String get trustedAutoCopyClipboardSubtitle =>
      'प्राप्त क्लिपबोर्ड टेक्स्ट को स्वतः OS क्लिपबोर्ड पर कॉपी करें';

  @override
  String get partialsFreeSpaceTitle => 'आवंटित स्थान खाली करें?';

  @override
  String partialsFreeSpaceBody(int count, String size) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other:
          'सभी $count अधूरी ट्रांसफर फ़ाइलें हटाएँ और डिस्क पर $size स्थान खाली करें?\n\nदोबारा भेजने पर ये ट्रांसफर 0% से शुरू होंगे।',
      one:
          '1 अधूरी ट्रांसफर फ़ाइल हटाएँ और डिस्क पर $size स्थान खाली करें?\n\nदोबारा भेजने पर यह ट्रांसफर 0% से शुरू होगा।',
    );
    return '$_temp0';
  }

  @override
  String partialsCleanAllWithSize(String size) {
    return 'सभी साफ़ करें ($size)';
  }

  @override
  String partialsFreedSpace(String size) {
    return '$size आवंटित स्थान खाली किया गया';
  }

  @override
  String partialsReservedOnDisk(String size) {
    return 'डिस्क पर $size आरक्षित';
  }

  @override
  String get partialsNoReservedSpace => 'कोई आरक्षित आंशिक स्थान नहीं';

  @override
  String partialsIncompleteCountHint(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other:
          '$count अधूरी फ़ाइलें — फिर से शुरू करने के लिए दोबारा भेजें या स्थान खाली करने के लिए साफ़ करें।',
      one:
          '1 अधूरी फ़ाइल — फिर से शुरू करने के लिए दोबारा भेजें या स्थान खाली करने के लिए साफ़ करें।',
    );
    return '$_temp0';
  }

  @override
  String get partialsAllSpaceClean =>
      'इस फ़ोल्डर में सभी पूर्व-आवंटित स्थान साफ़ है।';

  @override
  String get partialsCleanAll => 'सभी साफ़ करें';

  @override
  String get partialsScannedFolderLabel => 'स्कैन किया गया प्राप्ति फ़ोल्डर';

  @override
  String get partialsBrowseFolder => 'फ़ोल्डर चुनें';

  @override
  String get partialsScanAction => 'स्कैन करें';

  @override
  String get partialsEmptyFolder =>
      'इस फ़ोल्डर में कोई अधूरी (.pbpart) फ़ाइल नहीं मिली।';

  @override
  String partialsReceivedAllocated(
      String received, String percent, String allocated) {
    return '$received प्राप्त ($percent%) · $allocated आवंटित';
  }

  @override
  String partialsSegmentsHint(int done, int total) {
    return 'सेगमेंट: $done / $total — फिर से शुरू करने के लिए वही फ़ाइल दोबारा भेजें';
  }

  @override
  String partialsDeleteAndFree(String size) {
    return 'हटाएँ और $size खाली करें';
  }

  @override
  String partialsDeletedFreed(String fileName, String size) {
    return '$fileName.pbpart हटाया गया — $size खाली हुआ';
  }

  @override
  String get partialsScreenTitle => 'अधूरे ट्रांसफर और स्टोरेज';

  @override
  String get partialsRescanFolder => 'फ़ोल्डर पुनः स्कैन करें';

  @override
  String get settingsRenameDeviceTitle => 'इस डिवाइस का नाम बदलें';

  @override
  String get settingsDeviceNameLabel => 'डिवाइस का नाम';

  @override
  String get settingsDeviceNameHint => 'उदा. मेरा लैपटॉप या फ़ोन';

  @override
  String get settingsEnableAllFilesFirst =>
      'पहले \"सभी फ़ाइलों की अनुमति\" सक्षम करें, फिर अपना प्राप्ति फ़ोल्डर दोबारा चुनें।';

  @override
  String get settingsNoFolderSelected =>
      'कोई फ़ोल्डर नहीं चुना गया (या प्रदाता असमर्थित है)। Internal Storage या Downloads के भीतर कोई फ़ोल्डर चुनें।';

  @override
  String settingsCouldNotUseFolder(String error) {
    return 'फ़ोल्डर का उपयोग नहीं हो सका: $error';
  }

  @override
  String settingsPrivacyPolicyDialogTitle(String appName) {
    return '$appName गोपनीयता नीति';
  }

  @override
  String get privacySection1Title =>
      '1. ऑफ़लाइन-फ़र्स्ट और एंड-टू-एंड एन्क्रिप्टेड';

  @override
  String get privacySection1Body =>
      'ट्रांसफर सीधे आपके लोकल नेटवर्क पर Noise XX/NNpsk0 एन्क्रिप्शन के साथ होते हैं। कोई भी सर्वर आपकी फ़ाइलें, फ़ोल्डर, क्लिपबोर्ड आइटम या डिवाइस कुंजियाँ नहीं देखता।';

  @override
  String get privacySection2Title => '2. डेटा केवल आपके डिवाइस पर';

  @override
  String get privacySection2Body =>
      'सेटिंग्स, विश्वसनीय डिवाइस फ़िंगरप्रिंट, ट्रांसफर इतिहास और 5 MB रोलिंग सैनिटाइज़्ड लॉग केवल आपके डिवाइस पर रहते हैं। अस्थायी क्लिपबोर्ड आइटम 15 मिनट बाद अपने आप हट जाते हैं।';

  @override
  String get privacySection3Title => '3. वैकल्पिक गुमनाम आँकड़े (डिफ़ॉल्ट बंद)';

  @override
  String get privacySection3Body =>
      'यदि आप स्पष्ट रूप से अनुमति देते हैं, तो केवल सामान्य मेट्रिक्स (ऐप संस्करण, OS, ट्रांसपोर्ट वर्ग, त्रुटि कोड, आकार/गति श्रेणी) HTTPS पर भेजे जाते हैं और IP हेडर हटा दिए जाते हैं। तीसरे पक्ष के साथ कोई डेटा साझा नहीं होता, और आप सेटिंग्स में कभी भी सहमति वापस ले सकते हैं।';

  @override
  String get settingsOpenWebPolicy => 'वेब नीति खोलें';

  @override
  String get updateCheckDisabledTitle => 'अपडेट जाँच अक्षम है';

  @override
  String get updateCheckDisabledBody =>
      'अपडेट जाँच कंपाइल समय पर अक्षम है (DISABLE_UPDATE_CHECK=true)। कृपया अपने सिस्टम पैकेज मैनेजर या ऐप स्टोर से अपडेट करें।';

  @override
  String updateLatestInstalled(String latest, String installed) {
    return 'नवीनतम: v$latest  (इंस्टॉल: v$installed)';
  }

  @override
  String updateMinRecommended(String version) {
    return 'न्यूनतम अनुशंसित संस्करण v$version है। अपडेट करने की कड़ी सलाह दी जाती है।';
  }

  @override
  String get updateWhatsNew => 'नया क्या है';

  @override
  String get updateDownloadAction => 'अपडेट डाउनलोड करें';

  @override
  String get updateUpToDateTitle => 'आपका ऐप अप-टू-डेट है';

  @override
  String updateUpToDateBody(String appName, String version) {
    return '$appName v$version नवीनतम उपलब्ध संस्करण है।';
  }

  @override
  String get updateCheckUnavailableTitle => 'अपडेट जाँच उपलब्ध नहीं';

  @override
  String updateCheckUnavailableBody(String url) {
    return '$url तक नहीं पहुँचा जा सका। PeerBolt पूरी तरह ऑफ़लाइन काम करता है — इंटरनेट से जुड़ने पर पुनः प्रयास करें।';
  }

  @override
  String get diagnosticsModalTitle => 'सैनिटाइज़्ड डायग्नोस्टिक्स निर्यात';

  @override
  String get diagnosticsSaveJson => 'JSON फ़ाइल सहेजें';

  @override
  String diagnosticsSavedFile(String fileName) {
    return '$fileName सहेजा गया';
  }

  @override
  String diagnosticsSaveFailed(String error) {
    return 'डायग्नोस्टिक्स सहेजे नहीं जा सके: $error';
  }

  @override
  String get diagnosticsCopyTooltip => 'क्लिपबोर्ड पर कॉपी करें';

  @override
  String get diagnosticsCopied => 'डायग्नोस्टिक्स क्लिपबोर्ड पर कॉपी किए गए';

  @override
  String get diagnosticsReportGitHubTooltip =>
      'GitHub पर समस्या की रिपोर्ट करें';

  @override
  String get diagnosticsModalDescription =>
      'इसमें OS/ऐप संस्करण, क्रिप्टो बैकएंड, इंटरफ़ेस सारांश, फ़ायरवॉल स्थिति और अधिकतम 200 सैनिटाइज़्ड वायर त्रुटि कोड शामिल हैं। उपयोगकर्ता नाम, फ़ाइल पथ और IP पते हटा दिए जाते हैं।';

  @override
  String get settingsSectionDeviceStorage => 'डिवाइस और स्टोरेज';

  @override
  String get settingsRenameAction => 'नाम बदलें';

  @override
  String get settingsReceiveFolderTitle => 'प्राप्ति फ़ोल्डर';

  @override
  String get settingsChangeAction => 'बदलें';

  @override
  String get settingsResetDownloads =>
      'डिफ़ॉल्ट Downloads/PeerBolt पर रीसेट करें';

  @override
  String get settingsAllFilesAccessTitle =>
      'सभी फ़ाइलों की अनुमति (ज़ीरो-कॉपी)';

  @override
  String get settingsAllFilesGranted =>
      'स्वीकृत — सीधा सार्वजनिक Downloads और तेज़ बड़ी फ़ाइल ट्रांसफर';

  @override
  String get settingsAllFilesRequired =>
      'सार्वजनिक फ़ोल्डर में प्राप्ति और ज़ीरो-कॉपी भेजने के लिए आवश्यक';

  @override
  String get settingsGrantAction => 'अनुमति दें';

  @override
  String get settingsSectionConflictPolicy => 'फ़ाइल टकराव नीति';

  @override
  String get settingsConflictAutoRenameTitle => 'स्वतः नाम बदलें (अनुशंसित)';

  @override
  String get settingsConflictAutoRenameSubtitle =>
      'डुप्लिकेट को \"file (1).ext\" के रूप में सहेजता है और फ़ोल्डर सुरक्षित रूप से मर्ज करता है';

  @override
  String get settingsConflictSkipTitle => 'मौजूदा फ़ाइलें छोड़ें';

  @override
  String get settingsConflictSkipSubtitle =>
      'मौजूदा फ़ाइलों को बिना बदले रखता है और डुप्लिकेट ट्रांसफर छोड़ देता है';

  @override
  String get settingsConflictOverwriteTitle => 'मौजूदा फ़ाइलें ओवरराइट करें';

  @override
  String get settingsConflictOverwriteSubtitle =>
      'सत्यापन के बाद मौजूदा फ़ाइलों को बदल देता है; दोबारा भेजने पर पूरी हुई फ़ाइलें छोड़ने के बजाय फिर से भेजी जाएँगी';

  @override
  String get settingsConflictOverwriteWarning =>
      'चेतावनी: ओवरराइट करने पर नया ट्रांसफर सत्यापित होते ही समान नाम वाली मौजूदा फ़ाइलें बदल दी जाएँगी, और दोबारा भेजे गए फ़ोल्डर की पहले से पूरी हुई फ़ाइलें छोड़ने के बजाय शुरू से फिर से भेजी जाएँगी।';

  @override
  String get settingsSectionSpeedUnits => 'गति प्रदर्शन इकाइयाँ';

  @override
  String get settingsSectionLinkPrefs => 'लिंक प्राथमिकताएँ';

  @override
  String get settingsLinkAllTitle => 'सभी उपलब्ध लिंक उपयोग करें (तेज़ LAN)';

  @override
  String get settingsLinkAllSubtitle =>
      'Thunderbolt, 2.5G/1G ईथरनेट और Wi-Fi का एक साथ उपयोग करता है';

  @override
  String get settingsLinkPreferWiredTitle => 'वायर्ड लिंक को प्राथमिकता दें';

  @override
  String get settingsLinkPreferWiredSubtitle =>
      'Wi-Fi के बजाय Thunderbolt और ईथरनेट को प्राथमिकता देता है';

  @override
  String get settingsLinkWiredOnlyTitle => 'केवल वायर्ड';

  @override
  String get settingsLinkWiredOnlySubtitle =>
      'वायरलेस एडेप्टर पर ट्रांसफर अक्षम करता है';

  @override
  String get settingsSectionPrivacyLogging => 'गोपनीयता और लॉगिंग';

  @override
  String get settingsTrayTitle => 'सिस्टम ट्रे में चलता रखें';

  @override
  String get settingsTrayUnavailable =>
      'इस डेस्कटॉप (जैसे स्टॉक GNOME) पर AppIndicator ट्रे उपलब्ध नहीं है — विंडो बंद करने पर ऐप सामान्य रूप से बंद हो जाएगा।';

  @override
  String get settingsTraySubtitle =>
      'विंडो बंद करने पर PeerBolt सिस्टम ट्रे में छिप जाता है ताकि आस-पास के डिवाइस फ़ाइलें भेज सकें।';

  @override
  String get settingsLaunchAtLoginTitle => 'लॉगिन पर स्वतः शुरू करें';

  @override
  String get settingsLaunchAtLoginSubtitle =>
      'डेस्कटॉप में साइन इन करने पर PeerBolt अपने आप शुरू हो जाएगा।';

  @override
  String get settingsAutoClearClipboardTitle =>
      'प्राप्त क्लिपबोर्ड टेक्स्ट स्वतः साफ़ करें';

  @override
  String settingsAutoClearClipboardActive(int seconds) {
    return 'यदि बदला न गया हो, तो $seconds सेकंड बाद स्वतः कॉपी किया गया क्लिपबोर्ड टेक्स्ट साफ़ कर देता है।';
  }

  @override
  String get settingsAutoClearClipboardInactive =>
      'वैकल्पिक: संवेदनशील स्वतः कॉपी किए गए क्लिपबोर्ड टेक्स्ट को थोड़ी देर बाद अपने आप साफ़ करें।';

  @override
  String get settingsDimScreenTitle => 'ट्रांसफर के दौरान स्क्रीन मंद रखें';

  @override
  String get settingsDimScreenSubtitle =>
      'बड़े ट्रांसफर के दौरान बैटरी बचाने और गर्मी कम करने के लिए स्क्रीन की चमक कम रखता है।';

  @override
  String get settingsUnredactedLogTitle => 'अनरेडैक्टेड डीबग लॉगिंग';

  @override
  String get settingsUnredactedLogSubtitle =>
      'peerbolt.log (अधिकतम 5 MB) में सटीक फ़ाइल पथ और IP पते शामिल करता है। गोपनीयता के लिए बंद रखें।';

  @override
  String get settingsAnonymousStatsTitle => 'गुमनाम उपयोग आँकड़े (वैकल्पिक)';

  @override
  String get settingsStatsCompiledOut =>
      'कंपाइल समय पर अक्षम (DISABLE_TELEMETRY)।';

  @override
  String get settingsStatsSubtitle =>
      'डिफ़ॉल्ट बंद। केवल सामान्य संस्करण, OS, ट्रांसपोर्ट, त्रुटि कोड और आकार/गति श्रेणी भेजता है — कोई फ़ाइल नाम, IP या डिवाइस ID नहीं।';

  @override
  String settingsPrivacyPolicySubtitle(String domain) {
    return 'ऑफ़लाइन-फ़र्स्ट P2P · कोई तृतीय-पक्ष साझाकरण नहीं · $domain/privacy';
  }

  @override
  String settingsShareAppLinkSubtitle(String domain) {
    return 'आस-पास के डिवाइस को आमंत्रित करें · $domain/downloads';
  }

  @override
  String settingsLicensesSubtitle(String appName, String appVersion) {
    return '$appName $appVersion · तृतीय-पक्ष लाइसेंस';
  }

  @override
  String get settingsAutoUpdateTitle => 'स्वतः अपडेट जाँच';

  @override
  String get settingsAutoUpdateCompiledOut =>
      'कंपाइल समय पर अक्षम (DISABLE_UPDATE_CHECK)।';

  @override
  String get settingsAutoUpdateSubtitle =>
      'बिना किसी डिवाइस ID के HTTPS पर updates.json जाँचता है; ऑफ़लाइन होने पर शांत रहता है।';

  @override
  String get settingsCheckUpdatesTitle => 'अपडेट जाँचें';

  @override
  String settingsCheckUpdatesManaged(String version) {
    return 'v$version · पैकेज वितरण द्वारा प्रबंधित';
  }

  @override
  String settingsCheckUpdatesInstalled(String version, String domain) {
    return 'इंस्टॉल: v$version · $domain/updates.json';
  }

  @override
  String get settingsIdentityKeyTitle => 'पहचान कुंजी सुरक्षा';

  @override
  String settingsKeyWrapActive(String backend) {
    return 'हार्डवेयर KeyWrap सक्रिय ($backend)';
  }

  @override
  String get settingsKeyWrapFallback =>
      'रैप्ड कुंजी फ़ाइल मौजूद (सॉफ़्टवेयर फ़ॉलबैक)';

  @override
  String get settingsKeyWrapSoftware =>
      'सॉफ़्टवेयर कुंजी संग्रहण (इस प्लेटफ़ॉर्म पर OS हार्डवेयर कीस्टोर नहीं)';

  @override
  String get settingsCryptoBackendTitle => 'ट्रांसपोर्ट क्रिप्टो बैकएंड';

  @override
  String get settingsLinuxFirewallTitle =>
      'Linux फ़ायरवॉल नियम (41330–41349/tcp, 41318 व 5353/udp)';

  @override
  String settingsCopyCommand(String tool) {
    return '$tool कमांड कॉपी करें';
  }

  @override
  String settingsCopiedCommand(String tool) {
    return '$tool कमांड कॉपी किया गया';
  }

  @override
  String shareAppDialogTitle(String appName) {
    return '$appName साझा करें';
  }

  @override
  String shareAppDialogBody(String appName) {
    return '$appName डाउनलोड करने के लिए दूसरे फ़ोन या कंप्यूटर पर यह QR कोड स्कैन करें।';
  }

  @override
  String get shareAppCopiedLink => 'डाउनलोड लिंक कॉपी किया गया';

  @override
  String get mainDeviceNotSeenYet =>
      'डिवाइस अभी नहीं दिखा — भेजने के लिए किसी नज़दीकी डिवाइस पर टैप करें।';

  @override
  String mainSendingDirectly(String peerName, int session) {
    return '$peerName को सीधे भेजा जा रहा है (#$session)…';
  }

  @override
  String mainDirectShareFailed(String error) {
    return 'सीधा शेयर विफल रहा: $error';
  }

  @override
  String mainPairedAndTrusted(String peerName) {
    return 'पेयर और विश्वसनीय: $peerName';
  }

  @override
  String mainPreallocatedAcross(String size, int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count अधूरी फ़ाइलों में वर्तमान में $size पूर्व-आवंटित है।',
      one: '1 अधूरी फ़ाइल में वर्तमान में $size पूर्व-आवंटित है।',
    );
    return '$_temp0';
  }

  @override
  String get mainInspectPartials => 'अधूरी फ़ाइलें देखें';

  @override
  String get mainKeepForResume => 'फिर से शुरू करने हेतु रखें';

  @override
  String get mainKeepAnyway => 'फिर भी रखें';

  @override
  String mainCleanedFreed(String size) {
    return 'अधूरी फ़ाइलें साफ़ की गईं — $size खाली हुआ';
  }

  @override
  String mainCleanAndFree(String size) {
    return 'साफ़ करें और $size खाली करें';
  }

  @override
  String get mainUpdateRequiredTitle => 'अपडेट आवश्यक है';

  @override
  String mainProtocolIncompatibleBody(String appVersion, String appName) {
    return 'यह डिवाइस (v$appVersion) और दूसरा डिवाइस असंगत प्रोटोकॉल संस्करण चला रहे हैं।\n\nपुराने डिवाइस पर $appName अपडेट करें — या दोनों डिवाइस को नवीनतम संस्करण पर अपडेट करें — और पुनः प्रयास करें।';
  }

  @override
  String get mainCheckThisDevice => 'इस डिवाइस की जाँच करें';

  @override
  String get mainOpenDownloads => 'डाउनलोड खोलें';

  @override
  String mainInstalledLatest(String installed, String latest) {
    return 'इंस्टॉल: v$installed  →  नवीनतम: v$latest';
  }

  @override
  String sasIdentityChangedWarning(String peerName) {
    return 'चेतावनी: $peerName की क्रिप्टोग्राफ़िक पहचान बदल गई है! तभी पुष्टि करें जब आप जानते हों कि यह डिवाइस रीइंस्टॉल या रीसेट हुआ था।';
  }

  @override
  String sasPeerLabel(String peerName) {
    return 'डिवाइस: $peerName';
  }

  @override
  String get sasCompareCodeHint =>
      'नेटवर्क इंटरसेप्शन से बचने के लिए दोनों स्क्रीन पर सुरक्षा कोड की तुलना करें:';

  @override
  String sasSemanticsPin(String pin) {
    return 'पेयरिंग सुरक्षा कोड: $pin';
  }

  @override
  String sasSemanticsWords(String words) {
    return 'उच्च सुरक्षा शब्द: $words';
  }

  @override
  String sasKeyChangeAck(String peerName) {
    return 'मैंने सत्यापित कर लिया है कि $peerName रीसेट/रीइंस्टॉल हुआ था और कोड मेल खाते हैं';
  }

  @override
  String get offerExecutableWarning =>
      'चेतावनी: आने वाले ट्रांसफर में निष्पादन योग्य फ़ाइलें या स्क्रिप्ट शामिल हैं। सावधानी बरतें।';

  @override
  String offerFromSender(String senderName) {
    return 'प्रेषक: $senderName';
  }

  @override
  String get offerTotalSizeLabel => 'कुल आकार:';

  @override
  String get offerEstimating => 'अनुमान लगाया जा रहा है…';

  @override
  String offerItemsList(String items) {
    return 'आइटम: $items';
  }

  @override
  String get offerPolicyAutoRename => 'स्वतः नाम बदलें (name (1))';

  @override
  String get offerPolicyOverwrite => 'ओवरराइट करें';

  @override
  String get offerPolicyOverwriteWarning =>
      'सत्यापन के बाद समान नाम वाली मौजूदा फ़ाइलें बदल दी जाएँगी। दोबारा भेजे गए फ़ोल्डर की पहले से पूरी हुई फ़ाइलें भी फिर से ट्रांसफर होंगी।';

  @override
  String get offerPolicySkip => 'मौजूदा फ़ाइलें छोड़ें';

  @override
  String get offerAllowStorageHint =>
      'Downloads/PeerBolt में सहेजने के लिए फ़ाइल अनुमति दें, फिर दोबारा स्वीकार करें।';

  @override
  String get offerDeclineAndMute =>
      'अस्वीकार करें और इस सत्र के लिए म्यूट करें';

  @override
  String offerMutedSender(String senderName) {
    return 'इस सत्र के लिए $senderName के ऑफर म्यूट किए गए';
  }

  @override
  String get actionUndo => 'पूर्ववत करें';

  @override
  String get quickTextCopyAction => 'टेक्स्ट कॉपी करें';

  @override
  String get quickTextCopied => 'प्राप्त टेक्स्ट क्लिपबोर्ड पर कॉपी किया गया';

  @override
  String get quickTextOpenLink => 'लिंक खोलें';

  @override
  String get quickTextOpenLinkFailed =>
      'लिंक नहीं खुल सका — इसके बजाय क्लिपबोर्ड पर कॉपी किया गया।';

  @override
  String clipboardMediaMeta(String senderName, String size) {
    return '$senderName से • $size (अस्थायी)';
  }

  @override
  String get clipboardMediaPreviewUnavailable =>
      'प्रीव्यू उपलब्ध नहीं — खोलें या Downloads में सहेजें का उपयोग करें।';

  @override
  String get clipboardMediaEphemeralNote =>
      'अस्थायी रूप से सहेजा गया — स्थायी रखने के लिए Downloads में सहेजें।';

  @override
  String get clipboardMediaSaveToDownloads => 'Downloads में सहेजें';

  @override
  String clipboardMediaSavedTo(String fileName) {
    return '$fileName में सहेजा गया';
  }

  @override
  String clipboardMediaSaveFailed(String error) {
    return 'आइटम सहेजा नहीं जा सका: $error';
  }

  @override
  String activityExportRecordsTitle(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count ट्रांसफर रिकॉर्ड निर्यात करें (JSON)',
      one: '1 ट्रांसफर रिकॉर्ड निर्यात करें (JSON)',
    );
    return '$_temp0';
  }

  @override
  String get activityAnonymizedTitle => 'गुमनाम (गोपनीयता-सुरक्षित)';

  @override
  String activityCopiedRecords(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count रिकॉर्ड JSON के रूप में कॉपी किए गए।',
      one: '1 रिकॉर्ड JSON के रूप में कॉपी किया गया।',
    );
    return '$_temp0';
  }

  @override
  String activityCopiedAnonRecords(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count गुमनाम रिकॉर्ड JSON के रूप में कॉपी किए गए।',
      one: '1 गुमनाम रिकॉर्ड JSON के रूप में कॉपी किया गया।',
    );
    return '$_temp0';
  }

  @override
  String activitySentTo(String peerName) {
    return '$peerName को भेजा गया';
  }

  @override
  String activityReceivedFrom(String peerName) {
    return '$peerName से प्राप्त';
  }

  @override
  String get metricStatus => 'स्थिति';

  @override
  String get metricSize => 'आकार';

  @override
  String get metricDuration => 'अवधि';

  @override
  String get metricAvgSpeed => 'औसत गति';

  @override
  String get metricPeakSpeed => 'अधिकतम गति';

  @override
  String get metricFiles => 'फ़ाइलें';

  @override
  String get metricSymlinksSkipped => 'छोड़े गए सिमलिंक';

  @override
  String get metricMethod => 'विधि';

  @override
  String get metricLink => 'लिंक';

  @override
  String get metricActivePath => 'सक्रिय पथ';

  @override
  String get metricStreams => 'स्ट्रीम्स';

  @override
  String get metricRtt => 'RTT';

  @override
  String get metricBottleneck => 'बॉटलनेक';

  @override
  String get metricTcpRetrans => 'TCP Retrans';

  @override
  String get metricKernelRtt => 'Kernel RTT';

  @override
  String get metricWifi => 'Wi-Fi';

  @override
  String get metricSignal => 'सिग्नल';

  @override
  String get metricPhyLink => 'PHY लिंक';

  @override
  String get metricCollision => 'टकराव नीति';

  @override
  String get metricPeakStreams => 'अधिकतम स्ट्रीम्स';

  @override
  String get metricCipher => 'साइफ़र';

  @override
  String get metricCryptoBackend => 'क्रिप्टो बैकएंड';

  @override
  String get metricCompression => 'कम्प्रेशन';

  @override
  String get metricCompressionRaw => 'असंपीड़ित';

  @override
  String get metricResumed => 'पुनः शुरू';

  @override
  String metricResumedReused(String size) {
    return '$size पुनः उपयोग';
  }

  @override
  String get metricHashRetries => 'हैश पुनः प्रयास';

  @override
  String get metricPeerOs => 'पीयर OS';

  @override
  String get metricPeerApp => 'पीयर ऐप';

  @override
  String get metricPlatform => 'प्लेटफ़ॉर्म';

  @override
  String get activityThroughputTimeline => 'थ्रूपुट टाइमलाइन (1 Hz)';

  @override
  String activitySavedTo(String dir) {
    return 'सहेजा गया: $dir';
  }

  @override
  String get activityItemsHeading => 'आइटम:';

  @override
  String get activityExportJson => 'JSON निर्यात करें';

  @override
  String get activityOpenFolder => 'फ़ोल्डर खोलें';

  @override
  String get activityCancelSelection => 'चयन रद्द करें';

  @override
  String activitySelectedCount(int count) {
    return '$count चयनित';
  }

  @override
  String activityCompletedTotal(int count, String size) {
    return '$count पूर्ण · कुल $size';
  }

  @override
  String activityRecordedTransfers(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'कुल $count रिकॉर्ड किए गए ट्रांसफर',
      one: 'कुल 1 रिकॉर्ड किया गया ट्रांसफर',
    );
    return '$_temp0';
  }

  @override
  String get activitySelectAction => 'चुनें';

  @override
  String get activityClearHistoryTitle => 'ट्रांसफर इतिहास साफ़ करें?';

  @override
  String get activityClearHistoryBody =>
      'यह केवल ट्रांसफर लॉग साफ़ करता है। डिस्क पर आपकी प्राप्त फ़ाइलें नहीं हटाई जाएँगी।';

  @override
  String get activityClearLog => 'लॉग साफ़ करें';

  @override
  String get activityClearAction => 'साफ़ करें';

  @override
  String get activityHistoryEmpty =>
      'अभी तक कोई ट्रांसफर रिकॉर्ड नहीं हुआ है।\nपूर्ण, रोके गए और विफल ट्रांसफर गति विवरण के साथ यहाँ दिखेंगे।';

  @override
  String activityToPeerTime(String peerName, String time) {
    return '$peerName को · $time';
  }

  @override
  String activityFromPeerTime(String peerName, String time) {
    return '$peerName से · $time';
  }

  @override
  String activityRowMetrics(
      String size, String avgSpeed, String peakSpeed, String duration) {
    return '$size · औसत $avgSpeed · अधिकतम $peakSpeed · $duration';
  }

  @override
  String activitySkippedSymlinksSuffix(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: ' · $count सिमलिंक छोड़े गए',
      one: ' · 1 सिमलिंक छोड़ा गया',
    );
    return '$_temp0';
  }

  @override
  String get activityRemoveFromHistory => 'इतिहास से हटाएँ';

  @override
  String get activityDeleteFileTitle => 'फ़ाइल हटाएँ?';

  @override
  String activityDeleteFileBody(String fileName, String size) {
    return 'क्या \"$fileName\" ($size) को डिस्क से स्थायी रूप से हटाएँ?';
  }

  @override
  String get actionDelete => 'हटाएँ';

  @override
  String activityDeleteFailed(String error) {
    return 'हटाना विफल रहा: $error';
  }

  @override
  String activityIndexedGallery(int count) {
    return 'गैलरी के लिए $count फ़ाइल(ें) इंडेक्स की गईं';
  }

  @override
  String get activityRefreshFiles => 'फ़ाइलें ताज़ा करें';

  @override
  String activityItemsWithSize(int count, String size) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count आइटम · $size',
      one: '1 आइटम · $size',
    );
    return '$_temp0';
  }

  @override
  String get activityScanGallery => 'गैलरी स्कैन करें';

  @override
  String get activityReceivedEmpty =>
      'इस फ़ोल्डर में अभी तक कोई प्राप्त फ़ाइल नहीं मिली।';

  @override
  String get activityFolderLabel => 'फ़ोल्डर';

  @override
  String get activityNoAppToOpen =>
      'इस फ़ाइल को खोलने के लिए कोई ऐप नहीं मिला।';

  @override
  String get activityDeleteFileTooltip => 'फ़ाइल हटाएँ';

  @override
  String get nearbyPairDeviceTitle => 'QR या कोड से डिवाइस पेयर करें';

  @override
  String get nearbyPeerBoltQr => 'PeerBolt QR';

  @override
  String get nearbyWifiJoinQr => 'Wi-Fi जॉइन QR';

  @override
  String nearbyHotspotBanner(String ssid, String band, String passphrase) {
    return 'हॉटस्पॉट: $ssid · $band · पासवर्ड: $passphrase';
  }

  @override
  String get nearbyNoLocalAddressTitle => 'कोई लोकल Wi-Fi / LAN पता नहीं मिला';

  @override
  String get nearbyNoLocalAddressBody =>
      'सेलुलर और लूपबैक (127.0.0.1) पते लोकल ट्रांसफर के लिए उपयोग नहीं किए जा सकते। एक ही Wi-Fi से जुड़ें या हॉटस्पॉट चालू करें, फिर ताज़ा करें पर टैप करें।';

  @override
  String get nearbyRefreshNetwork => 'नेटवर्क ताज़ा करें';

  @override
  String get nearbyCopyPairingCode => 'पेयरिंग कोड कॉपी करें';

  @override
  String nearbyCopiedPairingCode(String code) {
    return 'पेयरिंग कोड $code कॉपी किया गया';
  }

  @override
  String get nearbyFullIpCodeHint =>
      'पूर्ण-IP कोड (कैंपस/एंटरप्राइज़ सबनेट पर काम करता है)';

  @override
  String get nearbyCopyFullIpCode => 'पूर्ण-IP कोड कॉपी करें';

  @override
  String nearbyCopiedFullIpCode(String code) {
    return 'पूर्ण-IP कोड $code कॉपी किया गया';
  }

  @override
  String get nearbyWifiQrHint =>
      'यह एक Wi-Fi नेटवर्क QR कोड है — पहले Wi-Fi से जुड़ने के लिए इसे अपने फ़ोन के कैमरा ऐप से स्कैन करें।';

  @override
  String get nearbyUnrecognizedQr =>
      'अज्ञात QR कोड। कृपया PeerBolt पेयरिंग QR स्कैन करें।';

  @override
  String get nearbyPairingQrScannedTitle => 'पेयरिंग QR स्कैन हो गया';

  @override
  String nearbyReadyToConnect(String target) {
    return '$target से जुड़ने के लिए तैयार। एक विकल्प चुनें:';
  }

  @override
  String nearbyReachablePeer(String name, int rttMs, String addr) {
    return 'उपलब्ध: $name • $rttMs ms ($addr)';
  }

  @override
  String get nearbyPeerFallback => 'डिवाइस';

  @override
  String get nearbyPairOnly => 'केवल पेयर करें';

  @override
  String get nearbyFolderAction => 'फ़ोल्डर';

  @override
  String get nearbySendFilesAction => 'फ़ाइलें भेजें';

  @override
  String get nearbyConnectingForPairing =>
      'पेयरिंग के लिए डिवाइस से जुड़ रहा है...';

  @override
  String nearbyStartingPairingSession(int session) {
    return 'पेयरिंग सत्र #$session शुरू हो रहा है...';
  }

  @override
  String nearbyPairingFailed(String error) {
    return 'पेयरिंग विफल रही: $error';
  }

  @override
  String nearbySendingTextToPeer(String peerName, int session) {
    return '$peerName को टेक्स्ट भेजा जा रहा है (सत्र #$session)...';
  }

  @override
  String get nearbyQuickTextTitle => 'त्वरित टेक्स्ट / क्लिपबोर्ड ड्रॉप';

  @override
  String get nearbyPasteAction => 'पेस्ट करें';

  @override
  String nearbyStagedFromClipboard(String summary) {
    return 'क्लिपबोर्ड से तैयार: $summary';
  }

  @override
  String get nearbyQuickTextHint =>
      'कोई लिंक, कमांड, Wi-Fi नोट या छोटा संदेश पेस्ट करें...';

  @override
  String get nearbyTapDeviceToSend =>
      'तुरंत भेजने के लिए किसी नज़दीकी डिवाइस पर टैप करें:';

  @override
  String get nearbyConnectByCodeTitle => 'कोड या IP से जुड़ें';

  @override
  String get nearbyCodeOrIpLabel => '6-अंकीय PIN, PB- कोड या ip:port';

  @override
  String get nearbyCodeOrIpHint => '084-073 या 192.168.1.100:41330';

  @override
  String nearbyFixHint(String hint) {
    return 'समाधान: $hint';
  }

  @override
  String nearbyLocalTargetSubnets(String localSubnets, String target) {
    return 'लोकल: $localSubnets  •  लक्ष्य: $target';
  }

  @override
  String get nearbyTrustedOnlyDevice => 'केवल विश्वसनीय डिवाइस';

  @override
  String get nearbyReachablePeerFallback => 'उपलब्ध डिवाइस';

  @override
  String get nearbyManualConnectTip =>
      'सुझाव: 6-अंकीय कोड देखने के लिए प्राप्त करने वाले डिवाइस पर \"पेयरिंग QR दिखाएँ\" खोलें।';

  @override
  String get nearbyPairAction => 'पेयर करें';

  @override
  String nearbyStartingTransfer(int session) {
    return 'ट्रांसफर सत्र #$session शुरू हो रहा है...';
  }

  @override
  String nearbyTransferInitFailed(String error) {
    return 'ट्रांसफर शुरू नहीं हो सका: $error';
  }

  @override
  String nearbyStartingFolderTransfer(int session) {
    return 'फ़ोल्डर ट्रांसफर सत्र #$session शुरू हो रहा है...';
  }

  @override
  String nearbyFolderTransferInitFailed(String error) {
    return 'फ़ोल्डर ट्रांसफर शुरू नहीं हो सका: $error';
  }

  @override
  String get nearbyClipboardEmpty =>
      'क्लिपबोर्ड खाली है (कोई फ़ाइल, छवि या टेक्स्ट नहीं मिला)।';

  @override
  String get nearbyClipboardTooLarge =>
      'क्लिपबोर्ड टेक्स्ट 1 MB त्वरित टेक्स्ट सीमा से अधिक है।';

  @override
  String nearbyReadyToShareClipboard(String summary) {
    return 'क्लिपबोर्ड से साझा करने के लिए तैयार: $summary';
  }

  @override
  String nearbyTestingLinkTitle(String peerName) {
    return '$peerName के साथ लिंक जाँच हो रही है';
  }

  @override
  String get nearbyTestingLinkBody =>
      '3 सेकंड का एन्क्रिप्टेड मेमोरी-ओनली परीक्षण चल रहा है (शून्य डिस्क I/O)…';

  @override
  String nearbyLinkTestResultTitle(String peerName) {
    return 'लिंक परीक्षण: $peerName';
  }

  @override
  String nearbyLinkEndpoint(String addr) {
    return 'एंडपॉइंट: $addr';
  }

  @override
  String nearbyLinkRtt(String rtt) {
    return 'RTT: $rtt';
  }

  @override
  String nearbyLinkCipher(String cipher) {
    return 'साइफ़र: $cipher';
  }

  @override
  String nearbyLinkRetransmits(int count) {
    return 'TCP रिट्रांसमिट्स: $count';
  }

  @override
  String nearbyLinkCwnd(int segs) {
    return 'कंजेशन विंडो: $segs segs';
  }

  @override
  String nearbyLinkTestFailed(String error) {
    return 'लिंक गति परीक्षण विफल रहा: $error';
  }

  @override
  String get nearbyWinFirewallBody =>
      'निजी नेटवर्क पर TCP 41330-41349 और UDP 41318/5353 की अनुमति दें ताकि नज़दीकी डिवाइस इस PC को खोज सकें और जुड़ सकें।';

  @override
  String get nearbyAllowPorts => 'पोर्ट की अनुमति दें';

  @override
  String get nearbyCopiedNetsh =>
      'netsh फ़ायरवॉल कमांड क्लिपबोर्ड पर कॉपी किया गया';

  @override
  String get nearbyCopyNetshCommand => 'netsh कमांड कॉपी करें';

  @override
  String get nearbyByCodeAction => 'कोड से';

  @override
  String get nearbyClearStagedItems => 'तैयार आइटम साफ़ करें';

  @override
  String get visibilityEveryone => 'सभी';

  @override
  String get visibilityTrustedOnly => 'विश्वसनीय';

  @override
  String get visibilityOff => 'बंद';

  @override
  String get nearbyHiddenBanner =>
      'नज़दीकी डिवाइसों से छिपा हुआ — आने वाले ट्रांसफर अवरुद्ध हैं, पर आप अभी भी भेज सकते हैं।';

  @override
  String nearbyMutedSendersCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'इस सत्र में $count म्यूट प्रेषक',
      one: 'इस सत्र में 1 म्यूट प्रेषक',
    );
    return '$_temp0';
  }

  @override
  String get nearbyUnmuteAll => 'सभी को अनम्यूट करें';

  @override
  String get nearbyLookingForDevices => 'नज़दीकी डिवाइस खोजे जा रहे हैं...';

  @override
  String get nearbyNotSeeingDeviceTitle => 'क्या आपका डिवाइस नहीं दिख रहा है?';

  @override
  String get nearbyNotSeeingDeviceTips =>
      '• दोनों डिवाइस को एक ही Wi-Fi, ईथरनेट या फ़ोन हॉटस्पॉट से जोड़ें।\n• सुनिश्चित करें कि दृश्यता \"सभी\" पर सेट है (या \"विश्वसनीय\" के लिए एक बार पेयर करें)।\n• कैंपस / पब्लिक Wi-Fi खोज रोक रहा है? सीधे QR या IP से पेयर करें।';

  @override
  String get nearbyShowQrCode => 'QR / कोड दिखाएँ';

  @override
  String get nearbyScanQr => 'QR स्कैन करें';

  @override
  String nearbyLinuxFirewallBlocking(String tool) {
    return 'क्या Linux फ़ायरवॉल खोज रोक रहा है? ($tool)';
  }

  @override
  String get nearbyCopyFirewallCommand => 'फ़ायरवॉल कमांड कॉपी करें';

  @override
  String get nearbyFirewallCommandCopied =>
      'फ़ायरवॉल कमांड क्लिपबोर्ड पर कॉपी किया गया';

  @override
  String nearbyPairingWithPeer(String peerName, int session) {
    return '$peerName के साथ पेयर हो रहा है (सत्र #$session)...';
  }

  @override
  String notifIncomingTitle(String sender) {
    return '$sender से फ़ाइल आ रही है';
  }

  @override
  String get notifIncomingClipboardBody => 'क्लिपबोर्ड ड्रॉप';

  @override
  String notifIncomingExecutableBody(String items, String size) {
    return 'निष्पादन योग्य फ़ाइलें · $items ($size) — समीक्षा आवश्यक';
  }

  @override
  String notifIncomingWithPolicyBody(String items, String size, String policy) {
    return '$items ($size) · $policy';
  }

  @override
  String notifSasTitle(String peer) {
    return '$peer के साथ कोड सत्यापित करें';
  }

  @override
  String notifSasKeyChangedTitle(String peer) {
    return 'सुरक्षा चेतावनी: $peer की कुंजी बदल गई';
  }

  @override
  String get notifSasKeyChangedBody =>
      'पहचान बदल गई है — विश्वास करने से पहले समीक्षा पर टैप करें।';

  @override
  String notifSasBody(String digits) {
    return 'PIN: $digits';
  }

  @override
  String notifSasBodyWithWords(String digits, String words) {
    return 'PIN: $digits · $words';
  }

  @override
  String get notifActionMatch => 'मेल खाता है';

  @override
  String get notifActionReject => 'अस्वीकार';

  @override
  String get notifActionCopy => 'कॉपी';

  @override
  String get notifActionOpenFile => 'फ़ाइल खोलें';

  @override
  String get notifActionOpenFolder => 'फ़ोल्डर खोलें';

  @override
  String get notifActionHistory => 'इतिहास';

  @override
  String get notifActionAutoAccept => 'ऑटो-एक्सेप्ट';

  @override
  String get notifActionInspectPartials => 'अधूरी फ़ाइलें';

  @override
  String notifCopiedFromTitle(String sender) {
    return '$sender से कॉपी किया गया';
  }

  @override
  String notifClipboardFromTitle(String sender) {
    return '$sender से क्लिपबोर्ड';
  }

  @override
  String notifClipboardImageTitle(String sender) {
    return '$sender से क्लिपबोर्ड छवि';
  }

  @override
  String notifClipboardDropTitle(String sender) {
    return '$sender से क्लिपबोर्ड आइटम';
  }

  @override
  String get notifDevicePairedTitle => 'डिवाइस पेयर हो गया';

  @override
  String notifDevicePairedBody(String peer) {
    return '$peer अब विश्वसनीय है।';
  }

  @override
  String notifReceivedFromTitle(String peer) {
    return '$peer से प्राप्त';
  }

  @override
  String notifSentToTitle(String peer) {
    return '$peer को भेजा गया';
  }

  @override
  String get notifTransferFailedTitle => 'ट्रांसफर विफल रहा';

  @override
  String get notifTransferPausedTitle => 'ट्रांसफर रोका गया';

  @override
  String notifTransferFailedBody(String peer, String reason) {
    return '$peer · $reason';
  }

  @override
  String transferSendingTo(String peer) {
    return '$peer को भेजा जा रहा है';
  }

  @override
  String transferReceivingFrom(String peer) {
    return '$peer से प्राप्त हो रहा है';
  }

  @override
  String get transferCancelDeletedSnack =>
      'ट्रांसफर रद्द किया गया — अधूरी फ़ाइलें हटा दी गईं।';

  @override
  String get transferPausedKeptSnack =>
      'ट्रांसफर रोका गया — फिर से शुरू करने के लिए अधूरी प्रगति सुरक्षित है।';

  @override
  String get transferCancelDeleteDialogBody =>
      'इस ट्रांसफर को तुरंत रोकें और आवंटित डिस्क स्थान खाली करने के लिए अधूरी फ़ाइलें हटा दें। प्रगति फिर से शुरू नहीं हो सकेगी।';

  @override
  String get transferPauseDialogBody =>
      'इस ट्रांसफर को अभी रोकें और डिस्क पर अधूरी प्रगति सुरक्षित रखें ताकि वही फ़ाइल दोबारा भेजने पर वहीं से आगे बढ़े।';

  @override
  String get transferStatsCompleted => 'पूर्ण';

  @override
  String get transferStatsCancelled => 'रद्द';

  @override
  String get transferStatsFailed => 'विफल';

  @override
  String get transferStatsCalculating => 'गणना हो रही है…';

  @override
  String transferStatsEtaRemaining(int mins, int secs) {
    return '$minsमि $secsसे शेष';
  }

  @override
  String transferStatsSummary(String avg, String peak, String duration) {
    return 'औसत $avg · अधिकतम $peak · $duration';
  }

  @override
  String transferFilesProgress(int done, int total) {
    return '$done / $total फ़ाइलें';
  }

  @override
  String transferFilesDoneOnly(int done) {
    return '$done फ़ाइलें';
  }

  @override
  String transferSymlinksSkipped(int count) {
    return '$count सिमलिंक छोड़े गए';
  }

  @override
  String get transferReviewOffer => 'ऑफर की समीक्षा करें';

  @override
  String get bannerExecutableReviewRequired =>
      'निष्पादन योग्य फ़ाइलें शामिल — स्वीकार करने से पहले समीक्षा करें';

  @override
  String get trustedEditSizeLimit => 'बदलें';

  @override
  String get trustedSizeLimitDialogTitle => 'स्वतः स्वीकार अधिकतम फ़ाइल आकार';

  @override
  String get trustedSizeLimitUnlimitedToggle => 'असीमित (कोई आकार सीमा नहीं)';

  @override
  String get trustedSizeLimitUnlimitedSubtitle =>
      'इस डिवाइस से किसी भी आकार के सुरक्षित ट्रांसफर स्वतः स्वीकार करें';

  @override
  String get trustedSizeLimitValueLabel => 'अधिकतम आकार';

  @override
  String get trustedSizeLimitValueHint => 'उदा. 500 या 2.5';

  @override
  String get trustedSizeLimitInvalidError =>
      '0 से बड़ी संख्या दर्ज करें (अधिकतम 10 TB)';

  @override
  String get trustedSizeLimitQuickPresets => 'त्वरित विकल्प';

  @override
  String get settingsNotificationsTitle => 'आने वाले अलर्ट और सूचनाएँ';

  @override
  String get settingsNotificationsGranted =>
      'अनुमत — फ़ाइल ऑफर, पेयरिंग कोड और पूर्ण ट्रांसफर के अलर्ट';

  @override
  String get settingsNotificationsRequired =>
      'आने वाले फ़ाइल ऑफर और प्रगति अलर्ट के लिए Android 13+ पर आवश्यक';

  @override
  String get clipboardImageCopyAction => 'छवि कॉपी करें';

  @override
  String get clipboardImageCopiedSnack => 'छवि क्लिपबोर्ड में कॉपी की गई।';

  @override
  String get clipboardImageCopyFailed => 'छवि क्लिपबोर्ड में कॉपी नहीं हो सकी।';

  @override
  String get clipboardMediaSavedBadge => 'सहेजा गया';

  @override
  String get clipboardMediaSavedInDownloads => 'PeerBolt में सहेजा गया';

  @override
  String get clipboardImageTempCacheNote =>
      'अस्थायी कैश में है — PeerBolt में रखने के लिए सहेजें पर टैप करें।';

  @override
  String get clipboardFileAlreadyInDownloads => 'सीधे PeerBolt में सहेजा गया।';

  @override
  String clipboardMediaSavedCount(int count) {
    return '$count आइटम PeerBolt में सहेजे गए';
  }

  @override
  String get clipboardMediaReceivedImage => 'प्राप्त क्लिपबोर्ड छवि';

  @override
  String get clipboardMediaReceivedFiles => 'प्राप्त क्लिपबोर्ड फ़ाइलें';

  @override
  String get clipboardMediaReceivedFile => 'प्राप्त क्लिपबोर्ड फ़ाइल';

  @override
  String notifCopiedImageTitle(String sender) {
    return '$sender से छवि कॉपी की गई';
  }

  @override
  String get transferBadgeFinalizing => 'सहेजा जा रहा…';

  @override
  String get metricNetworkSpeed => 'नेटवर्क गति';

  @override
  String get metricTransferSaving => 'ट्रांसफ़र / सहेजना';

  @override
  String get settingsDevicePeerIdTitle => 'डिवाइस पीयर आईडी';

  @override
  String get settingsCopyPeerIdTooltip => 'डिवाइस पीयर आईडी कॉपी करें';

  @override
  String settingsCopiedPeerId(String shortId) {
    return 'डिवाइस पीयर आईडी कॉपी की गई ($shortId)';
  }

  @override
  String get startupKeyringErrorTitle => 'सुरक्षित कीरिंग आवश्यक है';

  @override
  String get startupEngineErrorTitle => 'इंजन प्रारंभ नहीं हो सका';

  @override
  String get startupKeyringHelpLinux =>
      'अपनी डेस्कटॉप कीरिंग (GNOME Keyring या KDE KWallet) अनलॉक करें और सुनिश्चित करें कि org.freedesktop.secrets (libsecret-1) उपलब्ध है, फिर पुनः प्रयास करें।';

  @override
  String get startupKeyringHelpMacOS =>
      'इस डिवाइस की पहचान कुंजी अनलॉक करने के लिए PeerBolt को macOS Keychain की अनुमति दें, फिर पुनः प्रयास करें।';

  @override
  String get startupKeyringHelpGeneric =>
      'अपने OS का सुरक्षित कीस्टोर अनलॉक करें ताकि PeerBolt बिना प्लेनटेक्स्ट के इस डिवाइस की पहचान कुंजी सुरक्षित रख सके, फिर पुनः प्रयास करें।';

  @override
  String get startupRetryAction => 'पुनः प्रयास करें';

  @override
  String get startupKeyringMismatchHelp =>
      'इस डिवाइस की सहेजी गई पहचान कुंजी अब OS के सुरक्षित कीस्टोर से मेल नहीं खाती (जैसे रीइंस्टॉल, बैकअप रीस्टोर या कुंजी रीसेट के बाद)। पुनः प्रयास से यह ठीक नहीं होगी — नई कुंजी बनाने के लिए \'डिवाइस पहचान रीसेट करें\' पर टैप करें। डाउनलोड की गई फ़ाइलें, इतिहास और सेटिंग्स सुरक्षित रहेंगी, लेकिन पेयर किए गए डिवाइस दोबारा पेयर करने होंगे।';

  @override
  String get startupKeyringAuthHelp =>
      'अपने डिवाइस को PIN, पासवर्ड, पैटर्न या फ़िंगरप्रिंट से अनलॉक करें, फिर पुनः प्रयास करें।';

  @override
  String get startupKeyringVersionHelp =>
      'इस डिवाइस की सहेजी गई पहचान कुंजी इस ऐप संस्करण से नए फ़ॉर्मेट में है। PeerBolt अपडेट करें और पुनः प्रयास करें।';

  @override
  String get startupResetIdentityAction => 'डिवाइस पहचान रीसेट करें';

  @override
  String get startupResetIdentityDialogTitle => 'डिवाइस पहचान रीसेट करें?';

  @override
  String get startupResetIdentityDialogBody =>
      'PeerBolt अपठनीय पहचान कुंजी फ़ाइल हटाकर नई क्रिप्टोग्राफ़िक पहचान बनाएगा। आपकी प्राप्त फ़ाइलें, ट्रांसफ़र इतिहास और सेटिंग्स सुरक्षित रहेंगी, लेकिन पहले से पेयर किए गए डिवाइस दोबारा सत्यापन या पेयरिंग मांगेंगे।';

  @override
  String get startupResetIdentityConfirm => 'पहचान रीसेट करें';

  @override
  String get errTrustedOnlyTitle => 'केवल विश्वस्त मोड द्वारा रोका गया';

  @override
  String get errTrustedOnlyBody =>
      'दूसरा डिवाइस केवल विश्वस्त डिवाइस से ट्रांसफर स्वीकार करता है। पहले उसे \'सभी\' पर बदलें या QR कोड स्कैन करके पेयर करें।';

  @override
  String get errHiddenTitle => 'डिवाइस छिपा हुआ है';

  @override
  String get errHiddenBody =>
      'दूसरे डिवाइस की दृश्यता बंद है। कनेक्ट करने के लिए उसे \'सभी\' या \'केवल विश्वस्त\' पर बदलें।';

  @override
  String get errBlockedTitle => 'डिवाइस ब्लॉक किया गया है';

  @override
  String get errBlockedBody =>
      'इस डिवाइस से कनेक्शन ब्लॉक हैं। कनेक्ट करने के लिए इसे विश्वस्त डिवाइस में अनब्लॉक करें।';

  @override
  String get errSasCancelledTitle => 'सत्यापन रद्द हुआ';

  @override
  String get errSasCancelledBody =>
      'सुरक्षा कोड समय पर कन्फर्म नहीं हुआ या अस्वीकार कर दिया गया। फिर से प्रयास करें और दोनों स्क्रीन पर 6-अंकों का कोड मिलाएँ।';

  @override
  String get errConnectionDeclinedTitle => 'कनेक्शन अस्वीकार किया गया';

  @override
  String get errConnectionDeclinedBody =>
      'पेयरिंग पूरी होने से पहले दूसरे डिवाइस ने कनेक्शन बंद कर दिया। यदि वह \'केवल विश्वस्त\' या \'छिपा हुआ\' पर है, तो उसे \'सभी\' पर बदलें या QR कोड स्कैन करें।';

  @override
  String get errQrInvalidTitle => 'QR कोड समाप्त या अमान्य है';

  @override
  String get errQrInvalidBody =>
      'यह पेयरिंग QR कोड समाप्त हो चुका है या पहले उपयोग हो चुका है। नया कोड बनाने के लिए दूसरे डिवाइस पर \'पेयरिंग QR दिखाएँ\' खोलें।';

  @override
  String get errKeyChangedTitle => 'डिवाइस की पहचान बदल गई है';

  @override
  String get errKeyChangedBody =>
      'इस डिवाइस की सुरक्षा कुंजी बदल गई है (जैसे PeerBolt दोबारा इंस्टॉल करने के बाद)। भरोसा करने से पहले सुरक्षा कोड फिर से सत्यापित करें।';

  @override
  String get errAuthFailedTitle => 'सुरक्षा जांच विफल';

  @override
  String get errAuthFailedBody =>
      'एन्क्रिप्टेड कनेक्शन सत्यापित नहीं हो सका। जांचें कि दूसरा डिवाइस कनेक्शन की अनुमति देता है और फिर से पेयर करें।';

  @override
  String get errUnreachableTitle => 'डिवाइस तक नहीं पहुँच सके';

  @override
  String get errUnreachableBody =>
      'सुनिश्चित करें कि दोनों डिवाइस पर PeerBolt खुला है, दोनों एक ही Wi-Fi या केबल पर हैं, और कोई फ़ायरवॉल या गेस्ट Wi-Fi आइसोलेशन कनेक्शन को ब्लॉक नहीं कर रहा है।';

  @override
  String get errConnectionDroppedTitle => 'कनेक्शन बीच में टूट गया';

  @override
  String get errConnectionDroppedBody =>
      'पूरा होने से पहले नेटवर्क कनेक्शन टूट गया। दोनों डिवाइस को एक ही नेटवर्क पर रखें और फिर से भेजें — पूरा हिस्सा अपने आप आगे बढ़ेगा।';

  @override
  String get errTimeoutTitle => 'कनेक्शन का समय समाप्त';

  @override
  String get errTimeoutBody =>
      'दूसरे डिवाइस ने जवाब देना बंद कर दिया। Wi-Fi सिग्नल जांचें या स्क्रीन चालू रखें, फिर पुनः प्रयास करें।';

  @override
  String get errProtocolTitle => 'अप्रत्याशित ट्रांसफर त्रुटि';

  @override
  String get errProtocolBody =>
      'दूसरे डिवाइस से अप्रत्याशित डेटा मिला। सुनिश्चित करें कि दोनों डिवाइस पर PeerBolt का समान वर्ज़न है और फिर प्रयास करें।';

  @override
  String get errUpdateRequiredTitle => 'अपडेट आवश्यक है';

  @override
  String get errUpdateRequiredBody =>
      'दूसरा डिवाइस असंगत प्रोटोकॉल वर्ज़न का उपयोग कर रहा है। कनेक्ट करने के लिए पुराने ऐप को अपडेट करें।';

  @override
  String get errDeclinedTitle => 'ट्रांसफर अस्वीकार किया गया';

  @override
  String get errDeclinedBody =>
      'दूसरे व्यक्ति ने आने वाला ट्रांसफर अस्वीकार कर दिया।';

  @override
  String get errBusyTitle => 'डिवाइस व्यस्त है';

  @override
  String get errBusyBody =>
      'दूसरा डिवाइस अभी किसी अन्य ट्रांसफर को संभाल रहा है। थोड़ा इंतज़ार करें और फिर प्रयास करें।';

  @override
  String get errNoSpaceTitle => 'पर्याप्त स्टोरेज नहीं है';

  @override
  String get errNoSpaceBody =>
      'प्राप्त करने वाले ड्राइव में पर्याप्त खाली जगह नहीं है। जगह खाली करें या सेटिंग्स में दूसरा फ़ोल्डर चुनें।';

  @override
  String get errInvalidPathTitle => 'अमान्य फ़ाइल नाम';

  @override
  String get errInvalidPathBody =>
      'किसी फ़ाइल का नाम या पथ प्राप्त करने वाले डिवाइस पर अनुमत नहीं है। उसका नाम बदलें और फिर प्रयास करें।';

  @override
  String get errLimitExceededTitle => 'ट्रांसफर सीमा पार हो गई';

  @override
  String get errLimitExceededBody =>
      'यह ट्रांसफर सुरक्षा आकार या फ़ोल्डर गहराई सीमा से अधिक है। एक साथ कम आइटम भेजने का प्रयास करें।';

  @override
  String get errIntegrityFailedTitle => 'फ़ाइल सत्यापन विफल';

  @override
  String get errIntegrityFailedBody =>
      'ट्रांसफर का एक हिस्सा सुरक्षा चेकसम से मेल नहीं खाया। फिर से सत्यापित करने के लिए फ़ाइल दोबारा भेजें।';

  @override
  String get errStorageIoTitle => 'स्टोरेज एक्सेस त्रुटि';

  @override
  String get errStorageIoBody =>
      'चुने गए फ़ोल्डर में फ़ाइलें पढ़ी या सहेजी नहीं जा सकीं। फ़ोल्डर की अनुमति जांचें या सेटिंग्स में दूसरा डाउनलोड फ़ोल्डर चुनें।';

  @override
  String get errCancelledTitle => 'ट्रांसफर रद्द किया गया';

  @override
  String get errCancelledBody => 'पूरा होने से पहले ट्रांसफर रद्द कर दिया गया।';

  @override
  String get errSourceModifiedTitle => 'भेजते समय फ़ाइल बदल गई';

  @override
  String get errSourceModifiedBody =>
      'भेजे जाने के दौरान एक फ़ाइल बदल गई या हटा दी गई। सुनिश्चित करें कि वह संपादित नहीं हो रही है और फिर से भेजें।';

  @override
  String get errFsLimitTitle => 'ड्राइव फ़ाइल-आकार सीमा';

  @override
  String get errFsLimitBody =>
      'एक फ़ाइल गंतव्य ड्राइव की सीमा से बड़ी है (जैसे FAT32 पर अधिकतम 4 GB)। कोई दूसरा ड्राइव या फ़ोल्डर चुनें।';

  @override
  String errUnknownWireTitle(String hex) {
    return 'असमर्थित त्रुटि (0x$hex)';
  }

  @override
  String errUnknownWireBody(String hex) {
    return 'दूसरे डिवाइस ने एक नया त्रुटि कोड (0x$hex) भेजा है। यदि यह समस्या बनी रहे तो ऐप अपडेट करें।';
  }

  @override
  String get errGenericTitle => 'ट्रांसफर विफल';

  @override
  String get errGenericBody =>
      'ट्रांसफर के दौरान कुछ गलत हो गया। जांचें कि दोनों डिवाइस जुड़े हुए हैं और फिर प्रयास करें।';

  @override
  String get settingsAppearanceTitle => 'थीम और रूप';

  @override
  String get settingsAppearanceSystem => 'सिस्टम डिफ़ॉल्ट';

  @override
  String get settingsAppearanceLight => 'लाइट';

  @override
  String get settingsAppearanceDark => 'डार्क';

  @override
  String get settingsAppearanceSubtitle =>
      'अपनी पसंद की थीम और सरफ़ेस स्टाइल चुनें';

  @override
  String get themePresetSystem => 'सिस्टम ऑटो';

  @override
  String get themePresetLight => 'इलेक्ट्रिक डे';

  @override
  String get themePresetDark => 'मिडनाइट स्लेट';

  @override
  String get themePresetLiquidPrism => 'लिक्विड प्रिज़्म';

  @override
  String get themePresetAuroraFrost => 'अरोरा फ्रॉस्ट';

  @override
  String get themePresetFrutigerAero => 'फ्रूटिगर एयरो';

  @override
  String get themePresetHoloChrome => 'होलो क्रोम';

  @override
  String get themePresetSynthwaveVolt => 'सिंथवेव वोल्ट';

  @override
  String get themePresetBioAbyss => 'बायो एबिस';

  @override
  String get themePresetSunsetClay => 'सनसेट क्ले';

  @override
  String get themePresetPopBrutalist => 'पॉप ब्रूटलिस्ट';

  @override
  String get themePresetLavenderSoft => 'लैवेंडर सॉफ्ट';

  @override
  String get themeStyleAdaptive => 'एडाप्टिव';

  @override
  String get themeStyleClean => 'क्लीन M3';

  @override
  String get themeStyleLiquidGlass => 'लिक्विड ग्लास';

  @override
  String get themeStyleGlassmorphism => 'ग्लासमॉर्फिज़्म';

  @override
  String get themeStyleGlossyAqua => 'ग्लॉसी एक्वा';

  @override
  String get themeStyleIridescent => 'इरिडेसेंट';

  @override
  String get themeStyleNeonBloom => 'नियॉन ब्लूम';

  @override
  String get themeStyleBioGlass => 'बायो ग्लास';

  @override
  String get themeStyleClaymorphism => 'क्लेमॉर्फिज़्म';

  @override
  String get themeStyleNeoBrutalist => 'नियो-ब्रूटलिज़्म';

  @override
  String get themeStyleNeumorphism => 'न्यूमॉर्फिज़्म';
}
