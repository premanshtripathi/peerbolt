// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:ui' show AppExitResponse, ImageFilter;
import 'dart:async';
import 'dart:io';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'bridge_generated/models.dart';
import 'core/app_theme.dart';
import 'core/brand_config.dart';
import 'l10n/l10n.dart';
import 'core/engine_controller.dart';
import 'core/quick_text_helper.dart';
import 'core/update_checker.dart';
import 'core/share_intent_model.dart';
import 'native_channels/platform_channels.dart';
import 'features/nearby/nearby_screen.dart';
import 'features/onboarding/onboarding_wizard_screen.dart';
import 'features/peers/trusted_devices_screen.dart';
import 'features/settings/settings_diagnostics_screen.dart';
import 'features/transfers/activity_hub_screen.dart';
import 'features/transfers/partial_transfers_screen.dart';
import 'features/transfers/transfer_history_model.dart';
import 'features/transfers/transfer_progress_card.dart';
import 'features/transfers/send_receive_sheets.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  if (Platform.isAndroid) {
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    SystemChrome.setSystemUIOverlayStyle(
      const SystemUiOverlayStyle(
        statusBarColor: Colors.transparent,
        systemNavigationBarColor: Colors.transparent,
      ),
    );
  }
  runApp(
    const ProviderScope(
      child: PeerBoltApp(),
    ),
  );
}

final availableUpdateProvider = StateProvider<UpdateCheckResult?>((ref) => null);
final updateBannerDismissedProvider = StateProvider<bool>((ref) => false);
final engineInitializedProvider = StateProvider<bool>((ref) => false);
final engineStartupErrorProvider = StateProvider<String?>((ref) => null);

class PeerBoltApp extends ConsumerStatefulWidget {
  const PeerBoltApp({super.key});

  @override
  ConsumerState<PeerBoltApp> createState() => _PeerBoltAppState();
}

class _PeerBoltAppState extends ConsumerState<PeerBoltApp>
    with WidgetsBindingObserver {
  bool _bootInFlight = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    // Initialize the hot-restart-safe engine singleton (§9.1, §9.3)
    WidgetsBinding.instance.addPostFrameCallback((_) {
      unawaited(_bootEngine());
    });
  }

  Future<void> _bootEngineInner() async {
    if (mounted) {
      ref.read(engineStartupErrorProvider.notifier).state = null;
    }
    try {
      await ref.read(engineServiceProvider).initWithDefaults();
      if (!mounted) return;
      ref.read(appSettingsProvider.notifier).syncFromEngine();
      ref.read(partialTransfersProvider.notifier).loadActiveDir();
      ref.read(transferHistoryProvider.notifier).syncFromEngine();
      ref.read(engineInitializedProvider.notifier).state = true;
      if (!BrandConfig.updateCheckCompiledOut) {
        unawaited(() async {
          final result = await ref
              .read(engineServiceProvider)
              .checkForUpdates(manual: false);
          if (mounted && result.hasUpdate) {
            ref.read(availableUpdateProvider.notifier).state = result;
          }
        }());
      }
    } catch (e) {
      final keyWrapCode = ref.read(engineServiceProvider).lastKeyWrapErrorCode;
      final detail = (keyWrapCode != null &&
              keyWrapCode.isNotEmpty &&
              !e.toString().toUpperCase().contains(keyWrapCode.toUpperCase()))
          ? '$e [$keyWrapCode]'
          : e.toString();
      debugPrint('PeerBolt engine startup failed: $detail');
      if (mounted) {
        ref.read(engineStartupErrorProvider.notifier).state = detail;
      }
    }
  }

  Future<void> _bootEngine() async {
    if (_bootInFlight) return;
    _bootInFlight = true;
    try {
      await _bootEngineInner();
    } finally {
      _bootInFlight = false;
    }
  }

  Future<void> _resetIdentityAndBoot() async {
    if (_bootInFlight) return;
    _bootInFlight = true;
    try {
      await ref.read(engineServiceProvider).resetDeviceIdentity();
      await _bootEngineInner();
    } catch (e) {
      debugPrint('PeerBolt resetDeviceIdentity failed: $e');
      if (mounted) {
        ref.read(engineStartupErrorProvider.notifier).state = e.toString();
      }
    } finally {
      _bootInFlight = false;
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    ref.read(engineServiceProvider).dispose();
    super.dispose();
  }

  @override
  Future<AppExitResponse> didRequestAppExit() async {
    ref.read(engineServiceProvider).dispose();
    return AppExitResponse.exit;
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) {
      unawaited(ref.read(engineServiceProvider).refreshDiscoveryOnResume());
      if (Platform.isAndroid) {
        unawaited(_syncAndroidStorageOnResume());
      }
    } else if (state == AppLifecycleState.detached) {
      ref.read(engineServiceProvider).dispose();
    }
  }

  Future<void> _syncAndroidStorageOnResume() async {
    final migrated = await ref
        .read(engineServiceProvider)
        .refreshAndroidStorageDirectoryIfNeeded();
    if (!mounted || !migrated) return;
    ref.read(appSettingsProvider.notifier).syncFromEngine();
    ref.read(partialTransfersProvider.notifier).loadActiveDir();
  }

  @override
  Widget build(BuildContext context) {
    final localeCode = ref.watch(appSettingsProvider.select((s) => s.localeCode));
    final themeModeCode = ref.watch(appSettingsProvider.select((s) => s.themeMode));
    final themePreset = resolveThemePreset(themeModeCode);
    final lightTheme = themePreset == PeerBoltThemePreset.system
        ? _buildAppTheme(Brightness.light)
        : buildPeerBoltThemeForPreset(themePreset);
    final darkTheme = themePreset == PeerBoltThemePreset.system
        ? _buildAppTheme(Brightness.dark)
        : buildPeerBoltThemeForPreset(themePreset);
    final startupError = ref.watch(engineStartupErrorProvider);
    return MaterialApp(
      title: BrandConfig.appName,
      debugShowCheckedModeBanner: false,
      locale: resolveAppLocale(localeCode),
      localizationsDelegates: AppLocalizations.localizationsDelegates,
      supportedLocales: AppLocalizations.supportedLocales,
      theme: lightTheme,
      darkTheme: darkTheme,
      themeMode: resolveAppThemeMode(themeModeCode),
      home: startupError != null
          ? EngineStartupErrorScreen(
              errorMessage: startupError,
              onRetry: () => unawaited(_bootEngine()),
              onResetIdentity: () => unawaited(_resetIdentityAndBoot()),
            )
          : const MainNavigationShell(),
    );
  }
}

class EngineStartupErrorScreen extends StatelessWidget {
  final String errorMessage;
  final VoidCallback onRetry;
  final VoidCallback? onResetIdentity;

  const EngineStartupErrorScreen({
    super.key,
    required this.errorMessage,
    required this.onRetry,
    this.onResetIdentity,
  });

  bool get _isKeyringError {
    final upper = errorMessage.toUpperCase();
    return upper.contains('IDENTITY_KEYWRAP_REQUIRED') ||
        upper.contains('KEYWRAP') ||
        upper.contains('KEYRING') ||
        upper.contains('KEYCHAIN') ||
        upper.contains('KEYUNWRAP_ERROR');
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final upper = errorMessage.toUpperCase();
    final isKeyring = _isKeyringError;
    final isUnsupportedVersion = upper.contains('KEYWRAP_UNSUPPORTED_VERSION');
    final isAuthRequired = upper.contains('KEYWRAP_AUTH_REQUIRED');
    final isMismatch = upper.contains('KEYWRAP_KEY_MISSING') ||
        upper.contains('KEYWRAP_KEY_INVALIDATED') ||
        upper.contains('KEYWRAP_TAG_MISMATCH') ||
        upper.contains('INVALID_BLOB');
    final canResetIdentity = isKeyring &&
        !isUnsupportedVersion &&
        !isAuthRequired &&
        onResetIdentity != null &&
        (isMismatch || upper.contains('KEYUNWRAP_ERROR') || Platform.isAndroid);
    final helpText = !isKeyring
        ? errorMessage
        : isUnsupportedVersion
            ? l10n.startupKeyringVersionHelp
            : isAuthRequired
                ? l10n.startupKeyringAuthHelp
                : isMismatch
                    ? l10n.startupKeyringMismatchHelp
                    : Platform.isLinux
                        ? l10n.startupKeyringHelpLinux
                        : Platform.isMacOS
                            ? l10n.startupKeyringHelpMacOS
                            : l10n.startupKeyringHelpGeneric;
    return Scaffold(
      body: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 460),
            child: Card(
              child: Padding(
                padding: const EdgeInsets.all(24),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      isKeyring ? Icons.lock_outline_rounded : Icons.error_outline_rounded,
                      size: 48,
                      color: Theme.of(context).colorScheme.error,
                    ),
                    const SizedBox(height: 16),
                    Text(
                      isKeyring ? l10n.startupKeyringErrorTitle : l10n.startupEngineErrorTitle,
                      style: Theme.of(context).textTheme.titleLarge,
                      textAlign: TextAlign.center,
                    ),
                    const SizedBox(height: 12),
                    Text(
                      helpText,
                      textAlign: TextAlign.center,
                      style: Theme.of(context).textTheme.bodyMedium,
                    ),
                    if (isKeyring) ...[
                      const SizedBox(height: 12),
                      Text(
                        errorMessage,
                        textAlign: TextAlign.center,
                        maxLines: 4,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          fontFamily: 'monospace',
                          fontSize: 11,
                          color: Colors.grey,
                        ),
                      ),
                    ],
                    const SizedBox(height: 20),
                    Wrap(
                      alignment: WrapAlignment.center,
                      spacing: 12,
                      runSpacing: 10,
                      children: [
                        FilledButton.icon(
                          onPressed: onRetry,
                          icon: const Icon(Icons.refresh_rounded),
                          label: Text(l10n.startupRetryAction),
                        ),
                        if (canResetIdentity)
                          OutlinedButton.icon(
                            style: OutlinedButton.styleFrom(
                              foregroundColor: Theme.of(context).colorScheme.error,
                              side: BorderSide(
                                color: Theme.of(context).colorScheme.error.withValues(alpha: 0.6),
                              ),
                            ),
                            onPressed: () async {
                              final confirmed = await showDialog<bool>(
                                context: context,
                                builder: (dialogCtx) => AlertDialog(
                                  title: Text(l10n.startupResetIdentityDialogTitle),
                                  content: Text(l10n.startupResetIdentityDialogBody),
                                  actions: [
                                    TextButton(
                                      onPressed: () => Navigator.pop(dialogCtx, false),
                                      child: Text(l10n.actionCancel),
                                    ),
                                    FilledButton(
                                      style: FilledButton.styleFrom(
                                        backgroundColor: Theme.of(dialogCtx).colorScheme.error,
                                        foregroundColor: Theme.of(dialogCtx).colorScheme.onError,
                                      ),
                                      onPressed: () => Navigator.pop(dialogCtx, true),
                                      child: Text(l10n.startupResetIdentityConfirm),
                                    ),
                                  ],
                                ),
                              );
                              if (confirmed == true) {
                                onResetIdentity!();
                              }
                            },
                            icon: const Icon(Icons.restart_alt_rounded),
                            label: Text(l10n.startupResetIdentityAction),
                          ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

ThemeData _buildAppTheme(Brightness brightness) => buildPeerBoltTheme(brightness);

class MainNavigationShell extends ConsumerStatefulWidget {
  const MainNavigationShell({super.key});

  @override
  ConsumerState<MainNavigationShell> createState() =>
      _MainNavigationShellState();
}

class _MainNavigationShellState extends ConsumerState<MainNavigationShell>
    with WidgetsBindingObserver {
  int _currentIndex = 0;
  bool _dismissedStalePartialsReminder = false;

  String _formatReminderBytes(int bytes) =>
      formatTransferBytes(bytes, unit: ref.read(appSettingsProvider).speedUnit);
  String _formatBytes(int bytes) =>
      formatTransferBytes(bytes, unit: ref.read(appSettingsProvider).speedUnit);

  StreamSubscription<FfiEngineEvent>? _eventSub;
  StreamSubscription<int>? _restartSub;
  StreamSubscription<PendingSharePayload>? _shareSub;
  StreamSubscription<bool>? _dragHoverSub;
  StreamSubscription<ReceivedQuickTextEvent>? _quickTextSub;
  StreamSubscription<ReceivedClipboardMediaEvent>? _clipboardMediaSub;
  StreamSubscription<NotificationActionEvent>? _uiNotifActionSub;
  bool _isDesktopDragHovering = false;
  final Set<int> _handledFailureSessions = <int>{};
  final Set<int> _shownOfferSessions = <int>{};
  final Set<int> _shownSasSessions = <int>{};
  final Set<int> _terminalSessions = <int>{};
  final List<FfiEngineEvent> _modalQueue = <FfiEngineEvent>[];
  bool _modalShowing = false;
  int? _activeModalSession;
  VoidCallback? _dismissActiveModal;

  final _screens = const [
    NearbyScreen(),
    ActivityHubScreen(),
    TrustedDevicesScreen(),
    SettingsDiagnosticsScreen(),
  ];

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    final engine = ref.read(engineServiceProvider);
    _eventSub = engine.eventsStream.listen(_onEngineEvent);
    _restartSub = engine.engineRestartStream.listen((_) {
      _handledFailureSessions.clear();
      _shownOfferSessions.clear();
      _shownSasSessions.clear();
      _terminalSessions.clear();
      _modalQueue.clear();
      _dismissModalIfSessionMatches(_activeModalSession ?? -1);
      if (mounted) {
        ref.read(dismissedSessionProvider.notifier).state = null;
      }
    });
    PeerBoltPlatformChannel.ensureNativeCallbacksRegistered();
    _shareSub = PeerBoltPlatformChannel.sharedContentStream.listen(_handleIncomingShare);
    _dragHoverSub = PeerBoltPlatformChannel.dragHoverStream.listen((dragging) {
      if (mounted && _isDesktopDragHovering != dragging) {
        setState(() => _isDesktopDragHovering = dragging);
      }
    });
    _uiNotifActionSub =
        PeerBoltPlatformChannel.notificationActionStream.listen(_handleUiNotificationAction);
    _quickTextSub = engine.quickTextStream.listen((qt) async {
      if (!mounted) return;
      final unfocused = await _isAppUnfocused();
      if (unfocused) {
        if (!mounted) return;
        final l10n = context.l10n;
        final preview = qt.text.replaceAll(RegExp(r'\s+'), ' ').trim();
        final shortPreview = preview.length > 90 ? '${preview.substring(0, 90)}…' : preview;
        final actions = QuickTextHelper.buildReceivedTextNotificationActions(
          autoCopied: qt.autoCopied,
          hasUrl: qt.urls.isNotEmpty,
          copyLabel: l10n.notifActionCopy,
          openLinkLabel: l10n.quickTextOpenLink,
        );
        unawaited(PeerBoltPlatformChannel.showNotification(
          title: qt.autoCopied
              ? l10n.notifCopiedFromTitle(qt.senderName)
              : l10n.notifClipboardFromTitle(qt.senderName),
          body: shortPreview,
          urgent: true,
          id: 56000 + (qt.session % 500),
          session: qt.session,
          copyText: qt.autoCopied ? null : qt.text,
          actions: actions,
        ));
        return;
      }
      if (mounted) showReceivedQuickTextSheet(context, qt);
    });
    _clipboardMediaSub = engine.clipboardMediaStream.listen((media) async {
      if (!mounted) return;
      final unfocused = await _isAppUnfocused();
      if (unfocused) {
        if (!mounted) return;
        final l10n = context.l10n;
        final sizeStr = _formatBytes(media.sizeBytes);
        final alreadySaved =
            engine.savedClipboardPathForSession(media.session) != null;
        final spec = QuickTextHelper.buildReceivedClipboardMediaNotification(
          media,
          sizeStr,
          titleOverride: media.isImage
              ? (media.autoCopied
                  ? l10n.notifCopiedImageTitle(media.senderName)
                  : l10n.notifClipboardImageTitle(media.senderName))
              : l10n.notifClipboardDropTitle(media.senderName),
          bodyOverride: media.itemCount > 1
              ? l10n.itemsAndSize(media.itemCount, sizeStr)
              : '${media.fileName} · $sizeStr',
          alreadySaved: alreadySaved,
          copyLabel: l10n.notifActionCopy,
          saveLabel: l10n.actionSave,
          openLabel: l10n.actionOpen,
        );
        unawaited(PeerBoltPlatformChannel.showNotification(
          title: spec.title,
          body: spec.body,
          urgent: true,
          id: 56500 + (media.session % 500),
          session: media.session,
          actions: spec.actions,
        ));
        return;
      }
      if (mounted) showReceivedClipboardMediaSheet(context, ref, media);
    });
    if (Platform.isAndroid) {
      WidgetsBinding.instance.addPostFrameCallback((_) async {
        final initial = await PeerBoltPlatformChannel.consumeInitialShare();
        if (mounted && initial != null) {
          _handleIncomingShare(initial);
        }
      });
    }
  }

  void _handleIncomingShare(PendingSharePayload payload) {
    if (!mounted || payload.isEmpty) return;
    replacePendingShare(ref, payload);
    if (_currentIndex != 0) {
      setState(() => _currentIndex = 0);
    }
    final targetId = payload.targetPeerId;
    if (targetId != null && targetId.isNotEmpty) {
      unawaited(_tryDirectShareDispatch(payload, targetId));
    }
  }

  Future<void> _tryDirectShareDispatch(PendingSharePayload payload, String targetId) async {
    final engine = ref.read(engineServiceProvider);
    String? fallbackName;
    try {
      final m = engine.listTrustedPeers().where((p) => p.peerIdHex == targetId);
      if (m.isNotEmpty) fallbackName = m.first.displayName;
    } catch (_) {}
    var peer = engine.findOnlinePeerById(targetId, fallbackName: fallbackName);
    if (peer == null) {
      final completer = Completer<FfiPeerInfo?>();
      late StreamSubscription<FfiEngineEvent> sub;
      sub = engine.eventsStream.listen((ev) {
        if (ev is PeerFoundEvent || ev is PeerUpdatedEvent) {
          final found = engine.findOnlinePeerById(targetId, fallbackName: fallbackName);
          if (found != null && !completer.isCompleted) completer.complete(found);
        }
      });
      peer = await completer.future.timeout(const Duration(seconds: 4), onTimeout: () => null);
      await sub.cancel();
    }
    if (!mounted) return;
    if (peer == null) {
      final cachedAddrs = engine.cachedAddrsForPeer(targetId);
      if (cachedAddrs.isNotEmpty) {
        try {
          await engine.sendPendingPayloadToAddrs(
            payload: payload,
            targetAddrs: cachedAddrs,
            peerName: fallbackName ?? context.l10n.nearbyPeerFallback,
          );
          if (mounted) replacePendingShare(ref, null);
        } catch (e) {
          if (mounted) {
            ScaffoldMessenger.of(context).showSnackBar(
              SnackBar(content: Text('$e')),
            );
          }
        }
        return;
      }
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.mainDeviceNotSeenYet)),
      );
      return;
    }
    if (ref.read(pendingShareProvider) != payload) return;
    try {
      ref.read(pendingShareProvider.notifier).state = null;
      final session = await engine.sendPendingPayloadToPeer(payload: payload, peer: peer);
      if (session != null && mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.mainSendingDirectly(peer.displayName, session))),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              context.l10n.mainDirectShareFailed(
                formatUserFacingError(e, l10n: context.l10n),
              ),
            ),
            backgroundColor: Colors.red,
          ),
        );
      }
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed && mounted) {
      _pumpModalQueue();
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _eventSub?.cancel();
    _restartSub?.cancel();
    _shareSub?.cancel();
    _dragHoverSub?.cancel();
    _quickTextSub?.cancel();
    _clipboardMediaSub?.cancel();
    _uiNotifActionSub?.cancel();
    super.dispose();
  }

  Future<bool> _isAppUnfocused() async {
    if (Platform.isLinux || Platform.isWindows || Platform.isMacOS) {
      return !(await PeerBoltPlatformChannel.isWindowFocused());
    }
    return WidgetsBinding.instance.lifecycleState != AppLifecycleState.resumed;
  }

  void _dismissSessionNotifications(int session) {
    unawaited(PeerBoltPlatformChannel.dismissNotification(54000 + (session % 500)));
    unawaited(PeerBoltPlatformChannel.dismissNotification(54500 + (session % 500)));
  }

  void _handleUiNotificationAction(NotificationActionEvent ev) {
    if (!mounted) return;
    switch (ev.actionId) {
      case 'accept':
      case 'decline':
        if (ev.session > 0) {
          ref.read(pendingOffersProvider.notifier).removeSession(ev.session);
          _dismissModalIfSessionMatches(ev.session);
        }
        break;
      case 'sas_confirm':
      case 'sas_reject':
        if (ev.session > 0) {
          _dismissModalIfSessionMatches(ev.session);
        }
        break;
      case 'review':
        final matching = ref
            .read(pendingOffersProvider)
            .where((o) => o.session == ev.session)
            .toList();
        if (matching.isNotEmpty && !_modalShowing) {
          _modalQueue.removeWhere(
            (e) => e is IncomingOfferEvent && e.session == ev.session,
          );
          _modalQueue.insert(0, matching.first);
        }
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted) _pumpModalQueue();
        });
        break;
      case 'open_trusted':
        setState(() => _currentIndex = 2);
        ref.read(trustedPeersProvider.notifier).refresh();
        break;
      case 'open_partials':
        ref.read(activityTabIndexProvider.notifier).state = 2;
        setState(() => _currentIndex = 1);
        ref.read(partialTransfersProvider.notifier).loadActiveDir();
        break;
      case 'open_history':
        ref.read(activityTabIndexProvider.notifier).state = 0;
        setState(() => _currentIndex = 1);
        break;
      default:
        break;
    }
  }

  bool _isNonResumableError(FfiCoreError? err) {
    if (err == null) return false;
    // 0x04 Rejected, 0x06 NoSpace, 0x07 InvalidPath, 0x08 Limit, 0x09 HashMismatch, 0x0E UnsupportedFs
    const nonResumableWireCodes = {0x04, 0x06, 0x07, 0x08, 0x09, 0x0E};
    if (err.wireCode != null && nonResumableWireCodes.contains(err.wireCode)) {
      return true;
    }
    return !err.retryable && err.wireCode != 0x0B && err.wireCode != 0x0C;
  }

  void _enqueueModal(FfiEngineEvent event) {
    _modalQueue.add(event);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _pumpModalQueue();
    });
  }

  void _pumpModalQueue() {
    if (_modalShowing || _modalQueue.isEmpty || !mounted) return;
    if (Platform.isAndroid &&
        WidgetsBinding.instance.lifecycleState != AppLifecycleState.resumed) {
      return;
    }
    FfiEngineEvent? next;
    while (_modalQueue.isNotEmpty) {
      final candidate = _modalQueue.removeAt(0);
      final sess = candidate is IncomingOfferEvent
          ? candidate.session
          : (candidate is SasReadyEvent ? candidate.session : null);
      if (sess != null && _terminalSessions.contains(sess)) continue;
      if (candidate is IncomingOfferEvent &&
          !ref.read(pendingOffersProvider).any((o) => o.session == candidate.session)) {
        continue;
      }
      next = candidate;
      break;
    }
    if (next == null) return;
    _modalShowing = true;
    _dismissActiveModal = null;

    Future<void> future;
    if (next is IncomingOfferEvent) {
      _activeModalSession = next.session;
      future = showIncomingOfferSheet(
        context,
        ref,
        next,
        onRegisterDismiss: (cb) => _dismissActiveModal = cb,
      );
    } else if (next is SasReadyEvent) {
      _activeModalSession = next.session;
      future = showSasPairingModal(
        context,
        ref,
        next,
        onRegisterDismiss: (cb) => _dismissActiveModal = cb,
      );
    } else {
      _modalShowing = false;
      _activeModalSession = null;
      _pumpModalQueue();
      return;
    }

    future.whenComplete(() {
      _modalShowing = false;
      _activeModalSession = null;
      _dismissActiveModal = null;
      if (mounted) {
        _pumpModalQueue();
      }
    });
  }

  void _dismissModalIfSessionMatches(int session) {
    _terminalSessions.add(session);
    _dismissSessionNotifications(session);
    _modalQueue.removeWhere((ev) {
      if (ev is IncomingOfferEvent) return ev.session == session;
      if (ev is SasReadyEvent) return ev.session == session;
      return false;
    });
    if (_modalShowing && _activeModalSession == session) {
      final dismiss = _dismissActiveModal;
      _dismissActiveModal = null;
      dismiss?.call();
    }
  }

  void _onEngineEvent(FfiEngineEvent event) {
    if (event is IncomingOfferEvent) {
      final muted = ref.read(mutedOfferPeersProvider);
      if (muted.contains(event.muteKey)) {
        ref.read(engineServiceProvider).declineOffer(event.session, blockPeer: false);
        return;
      }
      if (_shownOfferSessions.add(event.session) && mounted) {
        unawaited(() async {
          if (await _isAppUnfocused() && mounted) {
            final l10n = context.l10n;
            final defaultPolicy = ref.read(appSettingsProvider).collisionPolicy;
            final policyLabel = switch (defaultPolicy) {
              FfiCollisionPolicy.autoRename => l10n.offerPolicyAutoRename,
              FfiCollisionPolicy.overwrite => l10n.offerPolicyOverwrite,
              FfiCollisionPolicy.skip => l10n.offerPolicySkip,
            };
            final sizeStr = _formatBytes(event.totalBytes);
            final itemsSummary = event.roots.isNotEmpty
                ? event.roots.take(2).join(', ') +
                    (event.roots.length > 2 ? ' +${event.roots.length - 2}' : '')
                : l10n.itemsAndSize(event.totalFiles, sizeStr);
            final body = event.hasExecutables
                ? l10n.notifIncomingExecutableBody(itemsSummary, sizeStr)
                : (event.isClipboard
                    ? l10n.notifIncomingClipboardBody
                    : l10n.notifIncomingWithPolicyBody(itemsSummary, sizeStr, policyLabel));
            final actions = event.hasExecutables
                ? <Map<String, String>>[
                    {'id': 'review', 'label': l10n.actionReview},
                    {'id': 'decline', 'label': l10n.actionDecline},
                  ]
                : <Map<String, String>>[
                    {'id': 'accept', 'label': l10n.actionAccept},
                    {'id': 'review', 'label': l10n.actionReview},
                    {'id': 'decline', 'label': l10n.actionDecline},
                  ];
            unawaited(PeerBoltPlatformChannel.showNotification(
              title: l10n.notifIncomingTitle(event.senderName),
              body: body,
              urgent: true,
              id: 54000 + (event.session % 500),
              session: event.session,
              actions: actions,
            ));
          }
        }());
        _enqueueModal(event);
      }
      return;
    }
    if (event is SasReadyEvent) {
      if (_shownSasSessions.add(event.session) && mounted) {
        unawaited(() async {
          if (await _isAppUnfocused() && mounted) {
            final l10n = context.l10n;
            final title = event.keyChanged
                ? l10n.notifSasKeyChangedTitle(event.peerName)
                : l10n.notifSasTitle(event.peerName);
            final body = event.keyChanged
                ? l10n.notifSasKeyChangedBody
                : (event.words.isNotEmpty
                    ? l10n.notifSasBodyWithWords(event.digits, event.words.join(' '))
                    : l10n.notifSasBody(event.digits));
            // Never allow 1-tap Match from OS notification when peer identity key changed!
            final actions = event.keyChanged
                ? <Map<String, String>>[
                    {'id': 'review', 'label': l10n.actionReview},
                    {'id': 'sas_reject', 'label': l10n.notifActionReject},
                  ]
                : <Map<String, String>>[
                    {'id': 'sas_confirm', 'label': l10n.notifActionMatch},
                    {'id': 'review', 'label': l10n.actionReview},
                    {'id': 'sas_reject', 'label': l10n.notifActionReject},
                  ];
            unawaited(PeerBoltPlatformChannel.showNotification(
              title: title,
              body: body,
              urgent: true,
              id: 54500 + (event.session % 500),
              session: event.session,
              actions: actions,
            ));
          }
        }());
        _enqueueModal(event);
      }
      return;
    }
    if (event is SessionStateEvent &&
        (event.state == FfiSessionState.waitingForAccept ||
            event.state == FfiSessionState.manifest)) {
      ref.read(trustedPeersProvider.notifier).refresh();
    }
    if (event is SessionStateEvent && event.state == FfiSessionState.manifest) {
      _dismissModalIfSessionMatches(event.session);
    }
    if (event is PeerPairedEvent) {
      _dismissModalIfSessionMatches(event.session);
      ref.read(trustedPeersProvider.notifier).refresh();
      unawaited(() async {
        if (await _isAppUnfocused() && mounted) {
          final l10n = context.l10n;
          unawaited(PeerBoltPlatformChannel.showNotification(
            title: l10n.notifDevicePairedTitle,
            body: l10n.notifDevicePairedBody(event.peerName),
            id: 55500 + (event.session % 500),
            session: event.session,
            actions: [
              {'id': 'open_trusted', 'label': l10n.notifActionAutoAccept},
            ],
          ));
        } else if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(context.l10n.mainPairedAndTrusted(event.peerName))),
          );
        }
      }());
      return;
    }
    if (event is SessionCompletedEvent) {
      _dismissModalIfSessionMatches(event.session);
      ref.read(partialTransfersProvider.notifier).loadActiveDir();
      ref.read(trustedPeersProvider.notifier).refresh();
      if (!event.success) {
        _handleFailedOrCancelledSession(event.session, cancelled: false);
      } else {
        final engine = ref.read(engineServiceProvider);
        if (!(engine.isReceiveSession(event.session) &&
            engine.isClipboardSession(event.session))) {
          unawaited(() async {
            if (await _isAppUnfocused() && mounted) {
              final l10n = context.l10n;
              final isRecv = engine.isReceiveSession(event.session);
              final peerName = engine.peerNameForSession(event.session) ?? l10n.nearbyPeerFallback;
              final skippedSuffix = event.skippedSymlinks > 0
                  ? l10n.activitySkippedSymlinksSuffix(event.skippedSymlinks)
                  : '';
              final body =
                  '${l10n.itemsAndSize(event.filesTransferred, _formatBytes(event.bytesTransferred))}$skippedSuffix';
              final fileNames = engine.fileNamesForSession(event.session);
              final actions = isRecv
                  ? <Map<String, String>>[
                      if (event.filesTransferred == 1 && fileNames.length == 1)
                        {'id': 'open_file', 'label': l10n.notifActionOpenFile}
                      else
                        {'id': 'open_folder', 'label': l10n.notifActionOpenFolder},
                      {'id': 'open_history', 'label': l10n.notifActionHistory},
                    ]
                  : <Map<String, String>>[
                      {'id': 'open_history', 'label': l10n.notifActionHistory},
                    ];
              unawaited(PeerBoltPlatformChannel.showNotification(
                title: isRecv
                    ? l10n.notifReceivedFromTitle(peerName)
                    : l10n.notifSentToTitle(peerName),
                body: body,
                id: 55000 + (event.session % 500),
                session: event.session,
                actions: actions,
              ));
            }
          }());
        }
      }
    } else if (event is SessionStateEvent &&
        (event.state == FfiSessionState.failed ||
            event.state == FfiSessionState.cancelled)) {
      _dismissModalIfSessionMatches(event.session);
      ref.read(partialTransfersProvider.notifier).loadActiveDir();
      _handleFailedOrCancelledSession(
        event.session,
        cancelled: event.state == FfiSessionState.cancelled,
      );
    }
  }

  void _handleFailedOrCancelledSession(int session, {required bool cancelled}) {
    if (!_handledFailureSessions.add(session)) return;
    final engine = ref.read(engineServiceProvider);
    if (engine.consumeDeclinedSession(session)) return;

    final userDeletePartial = engine.consumeUserCancelledSession(session);
    if (userDeletePartial != null) {
      Future<void>.delayed(const Duration(milliseconds: 350), () {
        if (mounted) {
          ref.read(partialTransfersProvider.notifier).loadActiveDir();
        }
      });
      unawaited(() async {
        final unfocused = await _isAppUnfocused();
        if (!mounted) return;
        final l10n = context.l10n;
        final msg = userDeletePartial
            ? l10n.transferCancelDeletedSnack
            : l10n.transferPausedKeptSnack;
        if (unfocused) {
          unawaited(PeerBoltPlatformChannel.showNotification(
            title: userDeletePartial
                ? l10n.transferCancelledTitle
                : l10n.notifTransferPausedTitle,
            body: msg,
            id: 55200 + (session % 500),
            session: session,
            actions: userDeletePartial
                ? const []
                : [{'id': 'open_partials', 'label': l10n.notifActionInspectPartials}],
          ));
        } else {
          ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(msg)));
        }
      }());
      return;
    }

    final err = engine.errorForSession(session);
    final conn = ref.read(sessionConnectionProvider);
    final connDetail = (conn != null && conn.session == session) ? conn.detail : null;
    if (!cancelled && isLocalPrivacyRejectionError(err, stateDetail: connDetail)) {
      return;
    }
    final remedy = err != null
        ? mapWireErrorToUserRemedy(err, l10n: mounted ? context.l10n : null)
        : null;
    final nonResumable = !cancelled && _isNonResumableError(err);

    final partials = engine.activeDownloadDir.isNotEmpty
        ? engine.listPartialTransfers(engine.activeDownloadDir)
        : const <FfiPartialTransfer>[];

    if (!mounted) return;

    // If app is unfocused/backgrounded, post an actionable OS notification instead of
    // popping an invisible in-app dialog.
    unawaited(() async {
      final unfocused = await _isAppUnfocused();
      if (!mounted) return;
      if (unfocused) {
        final l10n = context.l10n;
        final peerName = engine.peerNameForSession(session) ?? l10n.nearbyPeerFallback;
        final reason = remedy?.shortExplanation ??
            (cancelled ? l10n.transferCancelledTitle : l10n.transferFailedTitle);
        final hasRecvPartials = partials.isNotEmpty && engine.isReceiveSession(session);
        unawaited(PeerBoltPlatformChannel.showNotification(
          title: cancelled ? l10n.notifTransferPausedTitle : l10n.notifTransferFailedTitle,
          body: l10n.notifTransferFailedBody(peerName, reason),
          urgent: true,
          id: 55200 + (session % 500),
          session: session,
          actions: hasRecvPartials
              ? [{'id': 'open_partials', 'label': l10n.notifActionInspectPartials}]
              : [{'id': 'open_history', 'label': l10n.notifActionHistory}],
        ));
      }
    }());

    // Never open a blocking AlertDialog while backgrounded on Android.
    if (Platform.isAndroid &&
        WidgetsBinding.instance.lifecycleState != AppLifecycleState.resumed) {
      return;
    }

    // If this device holds allocated .part files from an interrupted receive,
    // prompt the user to either keep them for resume or immediately reclaim space.
    if (partials.isNotEmpty && engine.isReceiveSession(session)) {
      final totalAllocated =
          partials.fold<int>(0, (sum, item) => sum + item.bytesTotal);
      final sizeStr = formatStorageBytes(totalAllocated, unit: ref.read(appSettingsProvider).speedUnit);

      showDialog<void>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Row(
            children: [
              Icon(
                nonResumable ? Icons.error_outline : Icons.pause_circle_outline,
                color: nonResumable ? Colors.red : Colors.orange,
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  cancelled
                      ? 'Transfer Cancelled'
                      : (remedy?.title ?? 'Transfer Interrupted'),
                ),
              ),
            ],
          ),
          content: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (remedy != null) ...[
                Text(remedy.shortExplanation),
                const SizedBox(height: 12),
              ],
              Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: Colors.orange.withValues(alpha: 0.12),
                  borderRadius: BorderRadius.circular(8),
                ),
                child: Text(
                  ctx.l10n.mainPreallocatedAcross(sizeStr, partials.length),
                  style: const TextStyle(fontWeight: FontWeight.w600),
                ),
              ),
              const SizedBox(height: 10),
              Text(
                nonResumable
                    ? 'Resume is not recommended for this error. Clean up the allocated space now to free storage.'
                    : 'Keep the partial file if you plan to resume (re-sending the same file continues automatically), or clean it up to free $sizeStr now.',
                style: const TextStyle(fontSize: 13),
              ),
            ],
          ),
          actions: [
            TextButton(
              onPressed: () {
                Navigator.pop(ctx);
                ref.read(activityTabIndexProvider.notifier).state = 2;
                setState(() => _currentIndex = 1);
              },
              child: Text(ctx.l10n.mainInspectPartials),
            ),
            if (!nonResumable)
              OutlinedButton(
                onPressed: () => Navigator.pop(ctx),
                child: Text(ctx.l10n.mainKeepForResume),
              )
            else
              TextButton(
                onPressed: () => Navigator.pop(ctx),
                child: Text(ctx.l10n.mainKeepAnyway),
              ),
            FilledButton(
              style: FilledButton.styleFrom(backgroundColor: Colors.red),
              onPressed: () {
                Navigator.pop(ctx);
                final freed = ref
                    .read(partialTransfersProvider.notifier)
                    .deleteAllPartials();
                if (mounted) {
                  ScaffoldMessenger.of(context).showSnackBar(
                    SnackBar(
                      content: Text(
                        context.l10n.mainCleanedFreed(formatStorageBytes(freed, unit: ref.read(appSettingsProvider).speedUnit)),
                      ),
                    ),
                  );
                }
              },
              child: Text(ctx.l10n.mainCleanAndFree(sizeStr)),
            ),
          ],
        ),
      );
      return;
    }

    // Dedicated E_VERSION (0x02) update dialog (Phase 7 #43b N7).
    if (!cancelled && err != null && (err.wireCode == 0x02 || err.code == 'Version')) {
      showDialog<void>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Row(
            children: [
              const Icon(Icons.system_update_alt_rounded, color: Colors.orange),
              const SizedBox(width: 8),
              Expanded(child: Text(ctx.l10n.mainUpdateRequiredTitle)),
            ],
          ),
          content: Text(
            ctx.l10n.mainProtocolIncompatibleBody(
              BrandConfig.appVersion,
              BrandConfig.appName,
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(ctx).pop(),
              child: Text(ctx.l10n.actionClose),
            ),
            if (!BrandConfig.updateCheckCompiledOut)
              OutlinedButton(
                onPressed: () {
                  Navigator.of(ctx).pop();
                  unawaited(_checkForUpdatesFromDialog());
                },
                child: Text(ctx.l10n.mainCheckThisDevice),
              ),
            FilledButton.icon(
              icon: const Icon(Icons.open_in_new, size: 16),
              label: Text(ctx.l10n.mainOpenDownloads),
              onPressed: () {
                unawaited(PeerBoltPlatformChannel.openUrl(ref.read(engineServiceProvider).effectiveDownloadsUrl));
                Navigator.of(ctx).pop();
              },
            ),
          ],
        ),
      );
      return;
    }

    // No local partial files allocated — surface the error cleanly via SnackBar.
    if (!cancelled) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          backgroundColor: Colors.red.shade700,
          duration: const Duration(seconds: 5),
          content: Text(
            remedy != null
                ? '${remedy.title}: ${remedy.shortExplanation}'
                : 'Transfer session #$session failed.',
          ),
        ),
      );
    }
  }

  Future<void> _checkForUpdatesFromDialog() async {
    final result = await ref
        .read(engineServiceProvider)
        .checkForUpdates(manual: true);
    if (!mounted) return;
    if (result.hasUpdate) {
      ref.read(availableUpdateProvider.notifier).state = result;
      _showUpdateDetailsDialog(result);
      return;
    }
    final msg = result.status == UpdateCheckStatus.upToDate
        ? 'This device is already on the latest version (v${result.currentVersion}). Please update the other device.'
        : (result.errorDetail ?? 'Update check unavailable offline — update the older device from ${ref.read(engineServiceProvider).effectiveDownloadsUrl}.');
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(msg)));
  }

  void _showUpdateDetailsDialog(UpdateCheckResult result) {
    final manifest = result.manifest;
    if (manifest == null) return;
    final url = result.resolveDownloadUrl();
    final accent = switch (result.effectiveUrgency) {
      UpdateUrgency.security => Colors.red,
      UpdateUrgency.recommended => Colors.orange,
      UpdateUrgency.info => Colors.indigo,
    };
    showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Row(
          children: [
            Icon(
              result.effectiveUrgency == UpdateUrgency.security
                  ? Icons.security_update_warning_rounded
                  : Icons.system_update_alt_rounded,
              color: accent,
            ),
            const SizedBox(width: 8),
            Expanded(child: Text('${result.effectiveUrgency.label} · v${manifest.latestVersion}')),
          ],
        ),
        content: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                ctx.l10n.mainInstalledLatest(result.currentVersion, manifest.latestVersion),
                style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
              ),
              if (manifest.message.isNotEmpty) ...[
                const SizedBox(height: 10),
                Text(manifest.message, style: const TextStyle(fontSize: 13)),
              ],
              if (manifest.changelog.isNotEmpty) ...[
                const SizedBox(height: 10),
                Text(
                  ctx.l10n.updateWhatsNew,
                  style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 12.5),
                ),
                const SizedBox(height: 4),
                for (final item in manifest.changelog)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 3),
                    child: Text('• $item', style: const TextStyle(fontSize: 12.5)),
                  ),
              ],
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text(ctx.l10n.actionLater),
          ),
          FilledButton.icon(
            icon: const Icon(Icons.open_in_new, size: 16),
            label: Text(ctx.l10n.updateDownloadAction),
            onPressed: () {
              unawaited(PeerBoltPlatformChannel.openUrl(url));
              Navigator.of(ctx).pop();
            },
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    ref.watch(appSettingsProvider.select((s) => s.speedUnit));
    final engineInitialized = ref.watch(engineInitializedProvider);
    final partials = ref.watch(partialTransfersProvider);
    final appSettings = ref.watch(appSettingsProvider);
    if (engineInitialized && !appSettings.onboardingCompleted) {
      return OnboardingWizardScreen(
        initialDeviceName: appSettings.deviceName,
      initialLocaleCode: ref.read(appSettingsProvider).localeCode,
      onLocaleChanged: (code) => ref.read(appSettingsProvider.notifier).update(localeCode: code),
        initialDownloadDir: appSettings.downloadDir,
        adapter: OnboardingPlatformAdapter.live(
          onDesktopFolderPicked: (path, {bookmark}) async {
            await ref.read(appSettingsProvider.notifier).update(
                  downloadDir: path,
                  downloadDirBookmark: bookmark,
                  clearDownloadDirBookmark: bookmark == null,
                );
          },
        ),
        onRefreshAndroidDownloadDir: () async {
          final migrated = await ref
              .read(engineServiceProvider)
              .refreshAndroidStorageDirectoryIfNeeded();
          if (migrated) {
            ref.read(appSettingsProvider.notifier).syncFromEngine();
            ref.read(partialTransfersProvider.notifier).loadActiveDir();
          }
          return ref.read(appSettingsProvider).downloadDir;
        },
        onComplete: ({required deviceName, required skipped}) async {
          await ref.read(appSettingsProvider.notifier).update(
                deviceName: deviceName,
                onboardingCompleted: true,
              );
        },
      );
    }
    final availableUpdate = ref.watch(availableUpdateProvider);
    final updateBannerDismissed = ref.watch(updateBannerDismissedProvider);
    final showUpdateBanner = !BrandConfig.updateCheckCompiledOut &&
        !updateBannerDismissed &&
        availableUpdate != null &&
        availableUpdate.hasUpdate &&
        availableUpdate.manifest != null;
    final activeDir = appSettings.downloadDir;
    final showStatsConsent = !BrandConfig.telemetryCompiledOut &&
        !ref.read(engineServiceProvider).isTelemetryCompiledOut &&
        !appSettings.anonymousStatsPromptDismissed;
    final engineDir = ref.read(engineServiceProvider).activeDownloadDir;
    final partialsDir = activeDir.isNotEmpty ? activeDir : engineDir;
    final stalePartials = _dismissedStalePartialsReminder
        ? const StalePartialsSummary(count: 0, totalBytes: 0)
        : summarizeStalePartials(partials, partialsDir);
    final l10n = context.l10n;

    void onNavSelected(int idx) {
      setState(() => _currentIndex = idx);
      if (idx == 1) {
        ref.read(partialTransfersProvider.notifier).loadActiveDir();
      } else if (idx == 2) {
        ref.read(trustedPeersProvider.notifier).refresh();
      }
    }

    final bodyStack = Stack(
        children: [
          Column(
            children: [
              Expanded(child: _screens[_currentIndex]),
              if (showUpdateBanner)
                Material(
                  color: availableUpdate.effectiveUrgency == UpdateUrgency.security
                      ? Theme.of(context).colorScheme.errorContainer
                      : Theme.of(context).colorScheme.primaryContainer,
                  child: Padding(
                    padding: EdgeInsets.symmetric(
                      horizontal: pbResponsiveHorizontalPadding(
                        context,
                        maxContentWidth: 1080,
                        minPadding: 12,
                      ),
                      vertical: 6,
                    ),
                    child: Row(
                      children: [
                        Icon(
                          availableUpdate.effectiveUrgency == UpdateUrgency.security
                              ? Icons.security_update_warning_rounded
                              : Icons.system_update_alt_rounded,
                          size: 18,
                          color: availableUpdate.effectiveUrgency == UpdateUrgency.security
                              ? Theme.of(context).colorScheme.onErrorContainer
                              : Theme.of(context).colorScheme.onPrimaryContainer,
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            '${availableUpdate.effectiveUrgency.label}: v${availableUpdate.manifest!.latestVersion}'
                            '${availableUpdate.manifest!.message.isNotEmpty ? " — ${availableUpdate.manifest!.message}" : ""}',
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 12,
                              color: availableUpdate.effectiveUrgency == UpdateUrgency.security
                                  ? Theme.of(context).colorScheme.onErrorContainer
                                  : Theme.of(context).colorScheme.onPrimaryContainer,
                            ),
                          ),
                        ),
                        TextButton(
                          onPressed: () => _showUpdateDetailsDialog(availableUpdate),
                          child: Text(l10n.actionUpdate),
                        ),
                        IconButton(
                          icon: const Icon(Icons.close, size: 16),
                          tooltip: l10n.actionDismiss,
                          visualDensity: VisualDensity.compact,
                          onPressed: () =>
                              ref.read(updateBannerDismissedProvider.notifier).state = true,
                        ),
                      ],
                    ),
                  ),
                ),
              if (showStatsConsent)
                Card(
                  margin: EdgeInsets.fromLTRB(
                    pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 12),
                    6,
                    pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 12),
                    4,
                  ),
                  color: Theme.of(context).colorScheme.surfaceContainerHighest,
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(14, 10, 14, 10),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Row(
                          children: [
                            const Icon(Icons.shield_outlined, size: 18),
                            const SizedBox(width: 8),
                            Expanded(
                              child: Text(
                                l10n.statsPromptTitle(BrandConfig.appName),
                                style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 4),
                        Text(
                          l10n.statsPromptBody,
                          style: const TextStyle(fontSize: 11.5),
                        ),
                        const SizedBox(height: 8),
                        Wrap(
                          alignment: WrapAlignment.end,
                          spacing: 8,
                          runSpacing: 6,
                          children: [
                            TextButton(
                              onPressed: () => ref.read(appSettingsProvider.notifier).update(
                                    anonymousStatsEnabled: false,
                                    anonymousStatsPromptDismissed: true,
                                  ),
                              child: Text(l10n.statsPromptNoThanks),
                            ),
                            FilledButton.tonal(
                              onPressed: () => ref.read(appSettingsProvider.notifier).update(
                                    anonymousStatsEnabled: true,
                                    anonymousStatsPromptDismissed: true,
                                  ),
                              child: Text(l10n.statsPromptEnable),
                            ),
                          ],
                        ),
                      ],
                    ),
                  ),
                ),
          if (stalePartials.count > 0)
            Material(
              color: Theme.of(context).colorScheme.secondaryContainer,
              child: Padding(
                padding: EdgeInsets.symmetric(
                  horizontal: pbResponsiveHorizontalPadding(
                    context,
                    maxContentWidth: 1080,
                    minPadding: 12,
                  ),
                  vertical: 6,
                ),
                child: Row(
                  children: [
                    Icon(
                      Icons.cleaning_services_outlined,
                      size: 18,
                      color: Theme.of(context).colorScheme.onSecondaryContainer,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        l10n.stalePartialsBanner(
                          stalePartials.count,
                          _formatReminderBytes(stalePartials.totalBytes),
                        ),
                        style: TextStyle(
                          fontSize: 12,
                          color: Theme.of(context).colorScheme.onSecondaryContainer,
                        ),
                      ),
                    ),
                    TextButton(
                      onPressed: () {
                        ref.read(activityTabIndexProvider.notifier).state = 2;
                        setState(() {
                          _currentIndex = 1;
                          _dismissedStalePartialsReminder = true;
                        });
                        ref.read(partialTransfersProvider.notifier).loadActiveDir();
                      },
                      child: Text(l10n.actionReview),
                    ),
                    IconButton(
                      icon: const Icon(Icons.close, size: 18),
                      tooltip: l10n.actionDismiss,
                      visualDensity: VisualDensity.compact,
                      onPressed: () {
                        setState(() => _dismissedStalePartialsReminder = true);
                      },
                    ),
                  ],
                ),
              ),
            ),
              // Decoupled 10 Hz Progress Card pinned above navigation bar (§9.2)
              Builder(
                builder: (ctx) {
                  final pending = ref.watch(pendingOffersProvider);
                  if (pending.isEmpty) return const SizedBox.shrink();
                  final offer = pending.first;
                  final engine = ref.read(engineServiceProvider);
                  return Card(
                    margin: const EdgeInsets.fromLTRB(12, 6, 12, 4),
                    color: Theme.of(ctx).colorScheme.primaryContainer,
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                      child: Row(
                        children: [
                          Icon(
                            offer.isClipboard ? Icons.content_paste_go : Icons.download_rounded,
                            color: Theme.of(ctx).colorScheme.onPrimaryContainer,
                          ),
                          const SizedBox(width: 10),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Text(
                                  l10n.incomingFromSender(
                                    offer.isClipboard
                                        ? l10n.incomingKindClipboard
                                        : l10n.incomingKindFiles,
                                    offer.senderName,
                                  ),
                                  style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13),
                                  overflow: TextOverflow.ellipsis,
                                ),
                                Text(
                                  l10n.itemsAndSize(
                                    offer.totalFiles,
                                    _formatBytes(offer.totalBytes),
                                  ),
                                  style: const TextStyle(fontSize: 11.5),
                                ),
                              ],
                            ),
                          ),
                          if (offer.hasExecutables) ...[
                            TextButton(
                              onPressed: () {
                                ref.read(pendingOffersProvider.notifier).removeSession(offer.session);
                                _dismissModalIfSessionMatches(offer.session);
                                engine.declineOffer(offer.session, blockPeer: false);
                              },
                              child: Text(l10n.actionDecline),
                            ),
                            const SizedBox(width: 4),
                            FilledButton.icon(
                              icon: const Icon(Icons.shield_outlined, size: 16),
                              onPressed: () {
                                showIncomingOfferSheet(context, ref, offer);
                              },
                              label: Text(l10n.actionReview),
                            ),
                          ] else ...[
                            IconButton(
                              icon: const Icon(Icons.tune_rounded, size: 20),
                              tooltip: l10n.actionReview,
                              onPressed: () {
                                showIncomingOfferSheet(context, ref, offer);
                              },
                            ),
                            TextButton(
                              onPressed: () {
                                ref.read(pendingOffersProvider.notifier).removeSession(offer.session);
                                _dismissModalIfSessionMatches(offer.session);
                                engine.declineOffer(offer.session, blockPeer: false);
                              },
                              child: Text(l10n.actionDecline),
                            ),
                            const SizedBox(width: 4),
                            FilledButton(
                              onPressed: () async {
                                final (ok, destDir) = await engine.prepareReceiveDir(offer.session);
                                if (!ok) return;
                                final policy = ref.read(appSettingsProvider).collisionPolicy;
                                ref.read(pendingOffersProvider.notifier).removeSession(offer.session);
                                _dismissModalIfSessionMatches(offer.session);
                                engine.acceptOffer(
                                  session: offer.session,
                                  destDir: destDir,
                                  policy: policy,
                                );
                              },
                              child: Text(l10n.actionAccept),
                            ),
                          ],
                        ],
                      ),
                    ),
                  );
                },
              ),
              const TransferProgressCard(),
            ],
          ),
          if (_isDesktopDragHovering)
            Positioned.fill(
              child: IgnorePointer(
                child: Container(
                  color: Theme.of(context).colorScheme.primary.withValues(alpha: 0.12),
                  alignment: Alignment.center,
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 32, vertical: 24),
                    decoration: BoxDecoration(
                      color: context.pbColors.cardSurface,
                      borderRadius: BorderRadius.circular(22),
                      border: Border.all(
                        color: Theme.of(context).colorScheme.primary,
                        width: 2,
                      ),
                      boxShadow: [
                        BoxShadow(
                          blurRadius: 28,
                          offset: const Offset(0, 12),
                          color: Colors.black.withValues(alpha: 0.18),
                        ),
                      ],
                    ),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Container(
                          width: 56,
                          height: 56,
                          decoration: BoxDecoration(
                            color: Theme.of(context).colorScheme.primaryContainer,
                            borderRadius: BorderRadius.circular(16),
                          ),
                          child: Icon(
                            Icons.file_upload_outlined,
                            size: 30,
                            color: Theme.of(context).colorScheme.primary,
                          ),
                        ),
                        const SizedBox(height: 12),
                        Text(
                          l10n.dragDropTitle,
                          style: Theme.of(context).textTheme.titleMedium?.copyWith(
                                fontWeight: FontWeight.w700,
                              ),
                        ),
                        const SizedBox(height: 4),
                        Text(
                          l10n.dragDropSubtitle,
                          style: Theme.of(context).textTheme.bodySmall?.copyWith(
                                color: Theme.of(context).colorScheme.onSurfaceVariant,
                              ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
        ],
      );

    return LayoutBuilder(
      builder: (context, constraints) {
        final useRail = constraints.maxWidth >= 840;
        final extendedRail = constraints.maxWidth >= 1120;
        final pb = context.pbColors;

        if (useRail) {
          Widget rail = NavigationRail(
            selectedIndex: _currentIndex,
            extended: extendedRail,
            minWidth: 76,
            minExtendedWidth: 216,
            labelType: extendedRail
                ? NavigationRailLabelType.none
                : NavigationRailLabelType.all,
            leading: Padding(
              padding: EdgeInsets.fromLTRB(
                extendedRail ? 14 : 0,
                16,
                extendedRail ? 14 : 0,
                18,
              ),
              child: extendedRail
                  ? Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        const PeerBoltBrandMark(size: 30),
                        const SizedBox(width: 10),
                        Text(
                          BrandConfig.appName,
                          style: Theme.of(context).textTheme.titleMedium?.copyWith(
                                fontWeight: FontWeight.w800,
                                letterSpacing: -0.3,
                              ),
                        ),
                      ],
                    )
                  : const PeerBoltBrandMark(size: 32),
            ),
            onDestinationSelected: onNavSelected,
            destinations: [
              NavigationRailDestination(
                icon: const Icon(Icons.radar_rounded),
                selectedIcon: const Icon(Icons.radar_rounded),
                label: Text(l10n.navNearby),
              ),
              NavigationRailDestination(
                icon: Badge(
                  isLabelVisible: partials.isNotEmpty,
                  label: Text('${partials.length}'),
                  child: const Icon(Icons.swap_vert_circle_outlined),
                ),
                selectedIcon: Badge(
                  isLabelVisible: partials.isNotEmpty,
                  label: Text('${partials.length}'),
                  child: const Icon(Icons.swap_vert_circle),
                ),
                label: Text(l10n.navTransfers),
              ),
              NavigationRailDestination(
                icon: const Icon(Icons.verified_user_outlined),
                selectedIcon: const Icon(Icons.verified_user),
                label: Text(l10n.navTrusted),
              ),
              NavigationRailDestination(
                icon: const Icon(Icons.settings_outlined),
                selectedIcon: const Icon(Icons.settings),
                label: Text(l10n.navSettings),
              ),
            ],
          );

          if (pb.usesGlassBlur) {
            rail = ClipRect(
              child: BackdropFilter(
                filter: ImageFilter.blur(sigmaX: 16, sigmaY: 16),
                child: rail,
              ),
            );
          }

          return Stack(
            children: [
              const Positioned.fill(child: PeerBoltAmbientBackdrop()),
              Scaffold(
                backgroundColor: Colors.transparent,
                body: Row(
                  children: [
                    rail,
                    VerticalDivider(width: 1, thickness: 1, color: pb.borderSubtle),
                    Expanded(child: bodyStack),
                  ],
                ),
              ),
            ],
          );
        }

        Widget navBar = DecoratedBox(
          decoration: BoxDecoration(
            border: Border(
              top: BorderSide(color: pb.borderSubtle, width: pb.cardBorderWidth),
            ),
          ),
          child: NavigationBar(
            selectedIndex: _currentIndex,
            onDestinationSelected: onNavSelected,
            destinations: [
              NavigationDestination(
                icon: const Icon(Icons.radar_rounded),
                selectedIcon: const Icon(Icons.radar_rounded),
                label: l10n.navNearby,
              ),
              NavigationDestination(
                icon: Badge(
                  isLabelVisible: partials.isNotEmpty,
                  label: Text('${partials.length}'),
                  child: const Icon(Icons.swap_vert_circle_outlined),
                ),
                selectedIcon: Badge(
                  isLabelVisible: partials.isNotEmpty,
                  label: Text('${partials.length}'),
                  child: const Icon(Icons.swap_vert_circle),
                ),
                label: l10n.navTransfers,
              ),
              NavigationDestination(
                icon: const Icon(Icons.verified_user_outlined),
                selectedIcon: const Icon(Icons.verified_user),
                label: l10n.navTrusted,
              ),
              NavigationDestination(
                icon: const Icon(Icons.settings_outlined),
                selectedIcon: const Icon(Icons.settings),
                label: l10n.navSettings,
              ),
            ],
          ),
        );

        if (pb.usesGlassBlur) {
          navBar = ClipRect(
            child: BackdropFilter(
              filter: ImageFilter.blur(sigmaX: 16, sigmaY: 16),
              child: navBar,
            ),
          );
        }

        return Stack(
          children: [
            const Positioned.fill(child: PeerBoltAmbientBackdrop()),
            Scaffold(
              backgroundColor: Colors.transparent,
              body: bodyStack,
              bottomNavigationBar: navBar,
            ),
          ],
        );
      },
    );
  }
}
