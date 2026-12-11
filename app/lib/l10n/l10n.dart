// ignore: deprecated_member_use
import 'package:flutter/widgets.dart';
import 'generated/app_localizations.dart';
import 'generated/app_localizations_en.dart';

export 'generated/app_localizations.dart';

/// Maps persisted `settings.json` `localeCode` (`'system'`, `'en'`, `'hi'`)
/// to a [Locale] (or `null` to follow the OS locale) (#42c / F7).
Locale? resolveAppLocale(String localeCode) {
  switch (localeCode.trim().toLowerCase()) {
    case 'en':
      return const Locale('en');
    case 'hi':
      return const Locale('hi');
    default:
      return null;
  }
}

/// Safe localization accessor that falls back to English in bare widget tests
/// that do not install `AppLocalizations.localizationsDelegates`.
extension AppL10nContext on BuildContext {
  AppLocalizations get l10n =>
      Localizations.of<AppLocalizations>(this, AppLocalizations) ??
      AppLocalizationsEn();
}
