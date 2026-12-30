// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:isolate';
import 'dart:math';
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:path_provider/path_provider.dart';
import 'package:wakelock_plus/wakelock_plus.dart';
import '../bridge_generated/models.dart';
import 'visibility_policy.dart';
import '../bridge_generated/pb_ffi_bindings.dart';
import '../native_channels/platform_channels.dart';
import '../features/transfers/transfer_history_model.dart';
import 'persisted_formats.dart';
import 'safe_http.dart';
import 'update_checker.dart';
import 'anonymous_stats.dart';
import 'app_theme.dart';
import 'brand_config.dart';
import 'diagnostics_export.dart';
import 'pairing_code.dart';
import 'quick_text_helper.dart';
import 'share_intent_model.dart';
import 'speed_units.dart';
import 'speed_timeline.dart';
import 'link_intelligence.dart';
import '../l10n/generated/app_localizations.dart';

/// User actionable remedy mapping from §10.4 Error Catalog.
class UserRemedy {
  final String title;
  final String shortExplanation;
  final String actionLabel;
  final String? secondaryActionLabel;

  const UserRemedy({
    required this.title,
    required this.shortExplanation,
    required this.actionLabel,
    this.secondaryActionLabel,
  });
}

/// Returns true when the local receiver intentionally rejected an incoming
/// connection due to its own privacy/block policy (`Trusted Only`, `Hidden`, or `Blocked`).
bool isLocalPrivacyRejectionError(FfiCoreError? error, {String? stateDetail}) {
  final combined = '${error?.detail ?? ''} ${stateDetail ?? ''}'.toLowerCase();
  if (combined.trim().isEmpty) return false;
  return combined.contains('device visibility is trusted only') ||
      combined.contains('device visibility is hidden') ||
      combined.contains('peer is blocked');
}

/// Localized Error Catalog mapper per §10.4 with contextual detail inspection.
UserRemedy mapWireErrorToUserRemedy(
  FfiCoreError error, {
  AppLocalizations? l10n,
}) {
  final detailLower = (error.detail ?? '').toLowerCase();
  final codeUpper = error.code.toUpperCase();

  // 1. High-specificity semantic matches first (so Auth/Timeout/Connection details
  //    never get flattened into vague or misleading messages).
  if (detailLower.contains('trusted only')) {
    return UserRemedy(
      title: l10n?.errTrustedOnlyTitle ?? 'Blocked by Trusted Only',
      shortExplanation: l10n?.errTrustedOnlyBody ??
          'The other device only accepts transfers from trusted devices. Switch it to Everyone or scan its QR code to pair first.',
      actionLabel: 'Pair via QR',
    );
  }
  if (detailLower.contains('visibility is hidden') ||
      detailLower.contains('device is hidden')) {
    return UserRemedy(
      title: l10n?.errHiddenTitle ?? 'Device Is Hidden',
      shortExplanation: l10n?.errHiddenBody ??
          "The other device's visibility is turned off. Switch it to Everyone or Trusted Only to connect.",
      actionLabel: 'Dismiss',
    );
  }
  if (detailLower.contains('peer is blocked') || codeUpper.contains('BLOCKED')) {
    return UserRemedy(
      title: l10n?.errBlockedTitle ?? 'Device Blocked',
      shortExplanation: l10n?.errBlockedBody ??
          'Connections from this device are blocked. Unblock it in Trusted Devices if you want to connect.',
      actionLabel: 'Dismiss',
    );
  }
  if (codeUpper.contains('KEY_CHANGED') || detailLower.contains('key changed')) {
    return UserRemedy(
      title: l10n?.errKeyChangedTitle ?? 'Device Identity Changed',
      shortExplanation: l10n?.errKeyChangedBody ??
          "This device's security key changed (for example, after reinstalling PeerBolt). Verify the security code again before trusting it.",
      actionLabel: 'Verify Again',
    );
  }
  if (detailLower.contains('before verification') ||
      detailLower.contains('cancelled or rejected pairing')) {
    return UserRemedy(
      title: l10n?.errConnectionDeclinedTitle ?? 'Connection Declined',
      shortExplanation: l10n?.errConnectionDeclinedBody ??
          'The other device closed the connection before pairing finished. If it is set to Trusted Only or Hidden, switch it to Everyone or scan its QR code.',
      actionLabel: 'Pair Again',
    );
  }
  if (codeUpper.contains('CODE_MISMATCH') ||
      codeUpper.contains('SAS_MISMATCH') ||
      detailLower.contains('sas verification') ||
      detailLower.contains('sas rejected') ||
      detailLower.contains('timed out waiting for remote pairing')) {
    return UserRemedy(
      title: l10n?.errSasCancelledTitle ?? 'Verification Cancelled',
      shortExplanation: l10n?.errSasCancelledBody ??
          "The security code wasn't confirmed in time or was declined. Try again and confirm the 6-digit code on both screens.",
      actionLabel: 'Pair Again',
    );
  }
  if (detailLower.contains('qr ') ||
      detailLower.contains('pair_nonce') ||
      detailLower.contains('nonce expired') ||
      detailLower.contains('nonce already used') ||
      detailLower.contains('host key hash mismatch') ||
      detailLower.contains('invalid qr')) {
    return UserRemedy(
      title: l10n?.errQrInvalidTitle ?? 'QR Code Expired or Invalid',
      shortExplanation: l10n?.errQrInvalidBody ??
          'This pairing QR code has expired or was already used. Open Show Pairing QR on the other device for a fresh code.',
      actionLabel: 'Show QR Code',
    );
  }
  if (codeUpper.contains('ENOSPC') ||
      detailLower.contains('enospc') ||
      detailLower.contains('no space left') ||
      detailLower.contains('disk full')) {
    return UserRemedy(
      title: l10n?.errNoSpaceTitle ?? 'Not Enough Storage',
      shortExplanation: l10n?.errNoSpaceBody ??
          "The receiving drive doesn't have enough free space. Free up space or pick another folder in Settings.",
      actionLabel: 'Choose Another Folder',
    );
  }
  if (codeUpper.contains('CONNECTION_ERROR') ||
      codeUpper.contains('CONNECT_FAILED') ||
      codeUpper.contains('HOST_UNREACHABLE') ||
      detailLower.contains('connection refused') ||
      detailLower.contains('all candidates failed') ||
      detailLower.contains('candidates failed') ||
      detailLower.contains('no route to host') ||
      detailLower.contains('network is unreachable') ||
      detailLower.contains('host is down') ||
      detailLower.contains('connection failed') ||
      detailLower.contains('no candidate addresses') ||
      detailLower.contains('failed to join') ||
      detailLower.contains('joindata connect timeout') ||
      detailLower.contains('hello packet timed out')) {
    return UserRemedy(
      title: l10n?.errUnreachableTitle ?? "Couldn't Reach Device",
      shortExplanation: l10n?.errUnreachableBody ??
          'Make sure PeerBolt is open on both devices, both are on the same Wi-Fi or cable, and no firewall or guest-Wi-Fi isolation is blocking the connection.',
      actionLabel: 'Fix Firewall',
      secondaryActionLabel: 'Pair via QR',
    );
  }
  if (detailLower.contains('connection reset') ||
      detailLower.contains('broken pipe') ||
      detailLower.contains('unexpected eof') ||
      detailLower.contains('early eof') ||
      detailLower.contains('forcibly closed') ||
      detailLower.contains('software caused connection abort')) {
    return UserRemedy(
      title: l10n?.errConnectionDroppedTitle ?? 'Connection Interrupted',
      shortExplanation: l10n?.errConnectionDroppedBody ??
          'The network connection dropped before finishing. Keep both devices on the same network and send again — completed parts resume automatically.',
      actionLabel: 'Retry Transfer',
    );
  }
  if (detailLower.contains('permission denied') ||
      detailLower.contains('access is denied') ||
      detailLower.contains('read-only file system') ||
      detailLower.contains('operation not permitted')) {
    return UserRemedy(
      title: l10n?.errStorageIoTitle ?? 'Storage Access Error',
      shortExplanation: l10n?.errStorageIoBody ??
          "Couldn't read or save files in the selected folder. Check folder permissions or choose a different download folder in Settings.",
      actionLabel: 'Check Storage Permissions',
    );
  }

  // 2. Protocol wire codes 0x01..0x0E
  if (error.wireCode != null) {
    switch (error.wireCode) {
      case 0x01:
        return UserRemedy(
          title: l10n?.errProtocolTitle ?? 'Unexpected Transfer Error',
          shortExplanation: l10n?.errProtocolBody ??
              'Received unexpected data from the other device. Make sure both devices are running the same version of PeerBolt and try again.',
          actionLabel: 'Restart Transfer',
        );
      case 0x02:
        return UserRemedy(
          title: l10n?.errUpdateRequiredTitle ?? 'Update Required',
          shortExplanation: l10n?.errUpdateRequiredBody ??
              'The other device uses an incompatible protocol version. Update the older app to connect.',
          actionLabel: 'Check for Updates',
        );
      case 0x03:
        return UserRemedy(
          title: l10n?.errAuthFailedTitle ?? 'Security Check Failed',
          shortExplanation: l10n?.errAuthFailedBody ??
              'Could not verify the encrypted connection. Check that the other device allows connections and try pairing again.',
          actionLabel: 'Pair Again',
        );
      case 0x04:
        return UserRemedy(
          title: l10n?.errDeclinedTitle ?? 'Transfer Declined',
          shortExplanation: l10n?.errDeclinedBody ??
              'The other person declined the incoming transfer.',
          actionLabel: 'Dismiss',
        );
      case 0x05:
        return UserRemedy(
          title: l10n?.errBusyTitle ?? 'Device Is Busy',
          shortExplanation: l10n?.errBusyBody ??
              'The other device is handling another transfer right now. Wait a moment and try again.',
          actionLabel: 'Try Again Later',
        );
      case 0x06:
        return UserRemedy(
          title: l10n?.errNoSpaceTitle ?? 'Not Enough Storage',
          shortExplanation: l10n?.errNoSpaceBody ??
              "The receiving drive doesn't have enough free space. Free up space or pick another folder in Settings.",
          actionLabel: 'Choose Another Folder',
        );
      case 0x07:
        return UserRemedy(
          title: l10n?.errInvalidPathTitle ?? 'Unsupported File Name',
          shortExplanation: l10n?.errInvalidPathBody ??
              "A file name or folder path isn't allowed on the receiving device. Rename it and try again.",
          actionLabel: 'Review Files',
        );
      case 0x08:
        return UserRemedy(
          title: l10n?.errLimitExceededTitle ?? 'Transfer Limit Exceeded',
          shortExplanation: l10n?.errLimitExceededBody ??
              'This transfer exceeded a safety size or folder-depth limit. Try sending fewer items at once.',
          actionLabel: 'Cancel Transfer',
        );
      case 0x09:
        return UserRemedy(
          title: l10n?.errIntegrityFailedTitle ?? 'File Verification Failed',
          shortExplanation: l10n?.errIntegrityFailedBody ??
              "Part of the transfer didn't match its security checksum. Send the file again to re-verify it.",
          actionLabel: 'Retry Transfer',
        );
      case 0x0A:
        return UserRemedy(
          title: l10n?.errStorageIoTitle ?? 'Storage Access Error',
          shortExplanation: l10n?.errStorageIoBody ??
              "Couldn't read or save files in the selected folder. Check folder permissions or choose a different download folder in Settings.",
          actionLabel: 'Check Storage Permissions',
        );
      case 0x0B:
        return UserRemedy(
          title: l10n?.errCancelledTitle ?? 'Transfer Cancelled',
          shortExplanation: l10n?.errCancelledBody ??
              'The transfer was cancelled before finishing.',
          actionLabel: 'Dismiss',
        );
      case 0x0C:
        return UserRemedy(
          title: l10n?.errTimeoutTitle ?? 'Connection Timed Out',
          shortExplanation: l10n?.errTimeoutBody ??
              'The other device stopped responding. Check Wi-Fi signal or keep the screen awake, then retry.',
          actionLabel: 'Resume from Partials',
        );
      case 0x0D:
        return UserRemedy(
          title: l10n?.errSourceModifiedTitle ?? 'File Changed While Sending',
          shortExplanation: l10n?.errSourceModifiedBody ??
              "A file was modified or moved while being sent. Make sure it isn't being edited and send again.",
          actionLabel: 'Send Again',
        );
      case 0x0E:
        return UserRemedy(
          title: l10n?.errFsLimitTitle ?? 'Drive File-Size Limit',
          shortExplanation: l10n?.errFsLimitBody ??
              "A file exceeds the destination drive's limit (for example, 4 GB max on FAT32). Choose a different drive or folder.",
          actionLabel: 'Choose Another Drive',
        );
      default:
        final hex = error.wireCode!.toRadixString(16).toUpperCase().padLeft(2, '0');
        return UserRemedy(
          title: l10n?.errUnknownWireTitle(hex) ?? 'Unsupported Error (0x$hex)',
          shortExplanation: l10n?.errUnknownWireBody(hex) ??
              'The other device reported a newer error code (0x$hex). Update the app if this keeps happening.',
          actionLabel: 'Dismiss',
        );
    }
  }

  // 3. High-level non-wire FFI/platform error codes
  if (codeUpper.contains('NO_DEVICES') || codeUpper.contains('DISCOVERY_TIMEOUT')) {
    return const UserRemedy(
      title: 'No Devices Found',
      shortExplanation: 'Check that both devices are on the same Wi-Fi, or connect with a cable.',
      actionLabel: 'Show QR Code',
      secondaryActionLabel: 'Enter Address',
    );
  } else if (codeUpper.contains('LOCAL_NETWORK_PERMISSION') ||
      codeUpper.contains('PERMISSION_DENIED')) {
    return const UserRemedy(
      title: 'Local Network Access is Off',
      shortExplanation: 'PeerBolt requires Local Network permissions to find peers.',
      actionLabel: 'Open Settings',
    );
  } else if (codeUpper.contains('STORAGE_ERROR') || codeUpper.contains('IO_ERROR')) {
    return UserRemedy(
      title: l10n?.errStorageIoTitle ?? 'Storage Access Error',
      shortExplanation: l10n?.errStorageIoBody ??
          "Couldn't read or save files in the selected folder. Check folder permissions or choose a different download folder in Settings.",
      actionLabel: 'Check Storage Permissions',
    );
  } else if (codeUpper.contains('AUTH_ERROR') || codeUpper.contains('HANDSHAKE_ERROR')) {
    return UserRemedy(
      title: l10n?.errAuthFailedTitle ?? 'Security Check Failed',
      shortExplanation: l10n?.errAuthFailedBody ??
          'Could not verify the encrypted connection. Check that the other device allows connections and try pairing again.',
      actionLabel: 'Pair Again',
    );
  } else if (codeUpper.contains('LINK_LOST') || codeUpper.contains('DISCONNECTED')) {
    return UserRemedy(
      title: l10n?.errConnectionDroppedTitle ?? 'Connection Interrupted',
      shortExplanation: l10n?.errConnectionDroppedBody ??
          'The network connection dropped before finishing. Keep both devices on the same network and send again — completed parts resume automatically.',
      actionLabel: 'Cancel',
    );
  } else if (codeUpper.contains('ANDROID_LIMIT') || codeUpper.contains('FGS_TIMEOUT')) {
    return const UserRemedy(
      title: 'Background Limit Reached',
      shortExplanation: 'Android paused the background transfer. Open the app to resume.',
      actionLabel: 'Resume Transfer',
    );
  } else if (codeUpper.contains('BACKGROUNDED') || codeUpper.contains('IOS_SUSPENDED')) {
    return const UserRemedy(
      title: 'Transfer Paused',
      shortExplanation: 'Paused because PeerBolt left the screen. Return to continue.',
      actionLabel: 'Resume',
    );
  }

  return UserRemedy(
    title: l10n?.errGenericTitle ?? 'Transfer Failed',
    shortExplanation: l10n?.errGenericBody ??
        'Something went wrong during the transfer. Check that both devices are connected and try again.',
    actionLabel: 'Dismiss',
  );
}

/// Converts any thrown Dart, OS, or FFI error into a clean, user-actionable remedy.
UserRemedy mapAnyErrorToUserRemedy(Object error, {AppLocalizations? l10n}) {
  if (error is FfiCoreError) {
    return mapWireErrorToUserRemedy(error, l10n: l10n);
  }
  if (error is TimeoutException) {
    return UserRemedy(
      title: l10n?.errTimeoutTitle ?? 'Connection Timed Out',
      shortExplanation: l10n?.errTimeoutBody ??
          'The other device stopped responding. Check Wi-Fi signal or keep the screen awake, then retry.',
      actionLabel: 'Retry',
    );
  }
  if (error is SocketException) {
    return mapWireErrorToUserRemedy(
      FfiCoreError(
        code: 'CONNECTION_ERROR',
        retryable: true,
        messageKey: 'error.connection',
        detail: error.message,
      ),
      l10n: l10n,
    );
  }
  if (error is FileSystemException) {
    final msg = '${error.message} ${error.osError?.message ?? ''}'.trim();
    return mapWireErrorToUserRemedy(
      FfiCoreError(
        code: 'STORAGE_ERROR',
        retryable: false,
        messageKey: 'error.storage',
        detail: msg,
      ),
      l10n: l10n,
    );
  }
  final raw = error.toString().trim();
  return mapWireErrorToUserRemedy(
    FfiCoreError(
      code: 'UNKNOWN',
      retryable: false,
      messageKey: 'error.unknown',
      detail: raw,
    ),
    l10n: l10n,
  );
}

/// Formats any caught error as concise, plain-language guidance without raw FFI/stack text.
String formatUserFacingError(Object error, {AppLocalizations? l10n}) {
  final remedy = mapAnyErrorToUserRemedy(error, l10n: l10n);
  return '${remedy.title} — ${remedy.shortExplanation}';
}

/// Primary Flutter Engine Service wrapping C-ABI FFI bindings (§9.1, §9.2, §9.3).
class PeerBoltEngineService {
  final PbFfiBindings _bindings;
  Timer? _tickerTimer;
  bool _initialized = false;

  final _progressTickController = StreamController<FfiProgressTick>.broadcast();
  final _engineEventsController = StreamController<FfiEngineEvent>.broadcast();

  PeerBoltEngineService([PbFfiBindings? bindings])
      : _bindings = bindings ?? PbFfiBindings();

  Stream<FfiProgressTick> get progressStream => _progressTickController.stream;
  Stream<FfiEngineEvent> get eventsStream => _engineEventsController.stream;

  PbFfiBindings get bindings => _bindings;
  bool get isInitialized => _initialized;
  int get localPort => _initialized ? _bindings.engineLocalPort() : 0;

  /// Idempotent engine initialization safe across Dart hot restart (§9.1, §9.3).
  String init({FfiEngineConfig? config}) {
    if (_initialized) {
      final port = _bindings.engineLocalPort();
      if (port > 0) return 'already_initialized';
    }

    final cfg = config ?? const FfiEngineConfig();
    final peerId = _bindings.engineInit(cfg);
    _localPeerIdHex = peerId;
    _initialized = true;

    if (Platform.isAndroid || Platform.isLinux || Platform.isWindows || Platform.isMacOS) {
      unawaited(_loadCachedTrustedAddrs());
    }
    if (Platform.isAndroid) {
      PeerBoltPlatformChannel.ensureNativeCallbacksRegistered();
      _androidNotifCancelSub?.cancel();
      _androidNotifCancelSub =
          PeerBoltPlatformChannel.notificationCancelActionStream.listen(
        (ev) => _handleNotificationCancel(ev.session, deletePartial: ev.deletePartial),
      );
      if (_activeVisibility != FfiVisibilityMode.hidden) {
        unawaited(PeerBoltPlatformChannel.startStandbyDiscoveryService());
      }
      _quickClipSendSub?.cancel();
      _quickClipSendSub = PeerBoltPlatformChannel.quickClipboardSendStream
          .listen((ev) => unawaited(_handleQuickClipboardSend(ev)));
      _syncAndroidTrustedPeers();
    } else if (Platform.isLinux || Platform.isWindows || Platform.isMacOS) {
      PeerBoltPlatformChannel.ensureNativeCallbacksRegistered();
      _traySendClipboardSub?.cancel();
      _traySendClipboardSub =
          PeerBoltPlatformChannel.traySendClipboardStream.listen(
        (peerId) => unawaited(_handleTraySendClipboard(peerId)),
      );
    }

    if (Platform.isAndroid || Platform.isLinux || Platform.isWindows || Platform.isMacOS) {
      _notifActionSub?.cancel();
      _notifActionSub = PeerBoltPlatformChannel.notificationActionStream
          .listen((ev) => unawaited(_handleNotificationAction(ev)));
    }

    // Start 100 ms (10 Hz) decoupled ticker and event drain (§9.2)
    _tickerTimer?.cancel();
    _tickerTimer = Timer.periodic(const Duration(milliseconds: 100), (_) {
      _pollEngineEvents();
      _pollProgressTick();
    });

    // Sweep stale ephemeral clipboard staging files off the UI isolate
    unawaited(Isolate.run(() => PbFfiBindings().sweepClipboardPending(maxAgeSecs: 900))
        .catchError((_) => 0));
    _ifaceWatchTimer?.cancel();
    _ifaceReconcileTimer?.cancel();
    _ifaceReconcileTimer = null;
    _pendingReconfirmPeerIds.clear();
    _ifaceScanInFlight = false;
    _lastDiscoveryEpoch = DateTime.now().millisecondsSinceEpoch ~/ 600000;
    _emptyPeerTicks = 0;
    unawaited(_refreshInterfaceCacheOffUiThread(initialSeed: true));
    _ifaceWatchTimer = Timer.periodic(const Duration(seconds: 4), (_) {
      if (!_initialized) return;
      unawaited(_refreshInterfaceCacheOffUiThread(initialSeed: false));
    });
    _clipboardSweepTimer?.cancel();
    _clipboardSweepTimer = Timer.periodic(const Duration(minutes: 5), (_) {
      if (!_initialized) return;
      unawaited(Isolate.run(() => PbFfiBindings().sweepClipboardPending(maxAgeSecs: 900))
          .catchError((_) => 0));
    });

    return peerId;
  }

  void _handleNotificationCancel(int session, {bool deletePartial = false}) {
    if (session > 0) {
      cancelSession(session, deletePartial: deletePartial);
      return;
    }
    for (final activeSession in _activeTransferSessions.toList()) {
      cancelSession(activeSession, deletePartial: deletePartial);
    }
  }

  /// Graceful idempotent engine disposal (§9.3).
  void dispose() {
    _androidNotifCancelSub?.cancel();
    _androidNotifCancelSub = null;
    _traySendClipboardSub?.cancel();
    _traySendClipboardSub = null;
    _clipboardAutoClearTimer?.cancel();
    _clipboardAutoClearTimer = null;
    _notifActionSub?.cancel();
    _notifActionSub = null;
    _quickClipSendSub?.cancel();
    _quickClipSendSub = null;
    _peersById.clear();
    _activeTransferSessions.clear();
    _syncTransferKeepAlive();
    _tickerTimer?.cancel();
    _tickerTimer = null;
    _clipboardSweepTimer?.cancel();
    _clipboardSweepTimer = null;
    _visibilityRevertTimer?.cancel();
    _visibilityRevertTimer = null;
    _ifaceWatchTimer?.cancel();
    _ifaceWatchTimer = null;
    _ifaceReconcileTimer?.cancel();
    _ifaceReconcileTimer = null;
    _pendingReconfirmPeerIds.clear();
    if (_initialized) {
      _bindings.engineDispose();
      _initialized = false;
    }
  }

  String _dataDir = '';
  String _defaultDownloadDir = '';
  String _activeDownloadDir = '';
  String? _downloadDirBookmark;
  bool _refreshingAndroidStorage = false;
  FfiCollisionPolicy _defaultCollisionPolicy = FfiCollisionPolicy.autoRename;

  /// Normalizes trailing path separators (preserving bare root `/`).
  static String normalizeDirPath(String path) {
    final trimmed = path.trim();
    if (trimmed.length <= 1) return trimmed;
    return trimmed.replaceFirst(RegExp(r'[/\\]+$'), '');
  }

  /// Returns true when [path] is a virtual Android Scoped Storage root URI
  /// (`mediastore://...` or persistent SAF `content://...`).
  static bool isAndroidScopedStorageUri(String path) {
    final trimmed = path.trim();
    return trimmed.startsWith('mediastore://') || trimmed.startsWith('content://');
  }

  /// Formats a raw download destination (POSIX path, `mediastore://`, or SAF `content://` URI)
  /// into a clean user-facing folder label for Settings and Onboarding.
  static String formatDisplayDownloadDir(String raw) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return 'Loading...';
    if (trimmed.startsWith('mediastore://')) {
      final rest = trimmed.substring('mediastore://'.length).replaceFirst(RegExp(r'^/+'), '');
      if (rest.startsWith('Download/')) {
        return 'Downloads/${rest.substring('Download/'.length)}';
      }
      return rest.isNotEmpty ? rest : 'Downloads/PeerBolt';
    }
    if (trimmed.startsWith('content://')) {
      final idx = trimmed.indexOf('/tree/');
      if (idx >= 0) {
        final encoded = trimmed.substring(idx + '/tree/'.length);
        final decoded = Uri.decodeComponent(encoded);
        final colon = decoded.indexOf(':');
        if (colon >= 0) {
          final vol = decoded.substring(0, colon);
          final rel = decoded.substring(colon + 1);
          final prefix = vol.toLowerCase() == 'primary' ? 'Internal Storage' : vol;
          return rel.isEmpty ? prefix : '$prefix/$rel';
        }
        return decoded;
      }
      return 'Selected Android Folder';
    }
    return trimmed;
  }

  /// Returns true when [path] points to an Android app-private or temp fallback
  /// directory that should migrate to `/storage/emulated/0/Download/PeerBolt`
  /// once public storage access is granted.
  static bool isAndroidAppPrivatePath(String path) {
    final normalized = normalizeDirPath(path).replaceAll('\\', '/');
    if (normalized.isEmpty) return true;
    return normalized.contains('/Android/data/') ||
        normalized.startsWith('/data/user/') ||
        normalized.startsWith('/data/data/') ||
        normalized.contains('/cache/PeerBoltReceived');
  }

  /// Pure migration resolver used on startup and on Android permission resume.
  /// Preserves user-selected custom public directories while migrating stale
  /// app-private or macOS sandbox container paths to [defaultDir].
  static String resolveEffectiveDownloadDir({
    required String? savedDir,
    required String defaultDir,
    required bool isAndroid,
    required bool isMacOS,
  }) {
    final cleanDefault = normalizeDirPath(defaultDir);
    final cleanSaved = savedDir != null ? normalizeDirPath(savedDir) : '';
    if (cleanSaved.isEmpty) return cleanDefault;

    final isStaleAndroidPrivate = isAndroid &&
        isAndroidAppPrivatePath(cleanSaved) &&
        !isAndroidAppPrivatePath(cleanDefault);
    // Standardized Android 10+ builds use Scoped Storage (`mediastore://` / `content://`);
    // migrate legacy POSIX paths saved from earlier dev installs to `mediastore://Download/PeerBolt`.
    final isLegacyPosixOnScopedAndroid = isAndroid &&
        isAndroidScopedStorageUri(cleanDefault) &&
        !isAndroidScopedStorageUri(cleanSaved);
    if (isLegacyPosixOnScopedAndroid) {
      return cleanDefault;
    }
    final isStaleMacSandbox = isMacOS &&
        cleanSaved.contains('/Library/Containers/') &&
        !cleanDefault.contains('/Library/Containers/');

    if (isStaleAndroidPrivate || isStaleMacSandbox) {
      return cleanDefault;
    }
    return cleanSaved;
  }
  static const String localAppVersion = BrandConfig.appVersion;
  String? _identityKeyHex;
  String? _localOsVersion;
  String _activeDeviceName = 'PeerBolt Device';
  String _linkPreference = 'all';
  SpeedUnit _speedUnit = SpeedUnit.mbPerSec;
  final Map<int, PeakSpeedWindowTracker> _sessionPeakTrackers =
      <int, PeakSpeedWindowTracker>{};
  final Map<int, SpeedTimelineTracker> _sessionTimelines =
      <int, SpeedTimelineTracker>{};
  final StreamController<({int session, List<SpeedTimelineSample> samples})>
      _timelineController =
      StreamController<({int session, List<SpeedTimelineSample> samples})>.broadcast();

  Stream<({int session, List<SpeedTimelineSample> samples})> get timelineStream =>
      _timelineController.stream;

  List<SpeedTimelineSample> liveTimelineForSession(int session) =>
      _sessionTimelines[session]?.samples ?? const <SpeedTimelineSample>[];

  final Map<int, WifiLinkTelemetry> _sessionWifiTelemetry =
      <int, WifiLinkTelemetry>{};
  WifiLinkTelemetry? _latestWifiTelemetry;
  int _lastWifiPollMs = 0;
  final StreamController<WifiLinkTelemetry?> _wifiTelemetryController =
      StreamController<WifiLinkTelemetry?>.broadcast();

  Stream<WifiLinkTelemetry?> get wifiTelemetryStream =>
      _wifiTelemetryController.stream;

  WifiLinkTelemetry? get latestWifiTelemetry => _latestWifiTelemetry;
  bool _unredactedLogging = false;
  bool _dimScreenWhileTransferring = false;
  bool _minimizeToTray = Platform.isLinux || Platform.isWindows || Platform.isMacOS;
  bool _systemTrayAvailable = true;
  bool _launchAtLogin = false;
  int _clipboardAutoClearSeconds = 0;
  Timer? _clipboardAutoClearTimer;
  bool _anonymousStatsEnabled = false;
  bool _anonymousStatsPromptDismissed = false;
  bool _onboardingCompleted = false;
  String _localeCode = 'system';
  String _themeMode = 'system';
  late final AnonymousStatsClient _statsClient = AnonymousStatsClient();
  bool _autoUpdateCheckEnabled = !BrandConfig.updateCheckCompiledOut;
  DateTime? _lastUpdateCheckUtc;
  String? _lastUpdateManifestEtag;
  String? _verifiedCanonicalSiteUrl;
  String? _verifiedIssueTrackerUrl;
  String? _verifiedStatsEndpointUrl;

  late final UpdateCheckerClient _updateChecker = UpdateCheckerClient(
    signatureVerifier: (pubkeyHex, payloadJson, sigB64) {
      try {
        return _bindings.verifyManifestEd25519(
          pubkeyHex: pubkeyHex,
          payloadUtf8: payloadJson,
          sigB64: sigB64,
        );
      } catch (_) {
        return false;
      }
    },
  );
  UpdateCheckResult? _lastUpdateCheck;

  bool get isUpdateCheckCompiledOut => BrandConfig.updateCheckCompiledOut;
  UpdateCheckResult? get lastUpdateCheck => _lastUpdateCheck;

  String get effectiveWebsiteUrl =>
      _verifiedCanonicalSiteUrl ?? BrandConfig.websiteUrl;
  String get effectiveDownloadsUrl => _verifiedCanonicalSiteUrl != null
      ? '$_verifiedCanonicalSiteUrl/downloads'
      : BrandConfig.downloadsUrl;
  String get effectivePrivacyPolicyUrl => _verifiedCanonicalSiteUrl != null
      ? '$_verifiedCanonicalSiteUrl/privacy'
      : BrandConfig.privacyPolicyUrl;
  String get effectiveIssueTrackerUrl =>
      _verifiedIssueTrackerUrl ?? BrandConfig.issueTrackerUrl;
  String get effectiveStatsEndpointUrl =>
      _verifiedStatsEndpointUrl ?? BrandConfig.statsEndpointUrl;

  Future<UpdateCheckResult> checkForUpdates({bool manual = false}) async {
    final primaryOverride = _verifiedCanonicalSiteUrl != null
        ? '$_verifiedCanonicalSiteUrl/updates.json'
        : null;
    final result = await _updateChecker.check(
      enabled: _autoUpdateCheckEnabled,
      isManual: manual,
      lastCheckedAt: _lastUpdateCheckUtc,
      cachedEtag: _lastUpdateManifestEtag,
      primaryManifestUrlOverride: primaryOverride,
    );
    _lastUpdateCheck = result;

    if (!result.skippedByCooldown &&
        (result.status == UpdateCheckStatus.upToDate ||
            result.status == UpdateCheckStatus.updateAvailable)) {
      var persistNeeded = true;
      _lastUpdateCheckUtc = DateTime.now().toUtc();
      if (result.etag != null && result.etag!.trim().isNotEmpty) {
        _lastUpdateManifestEtag = result.etag!.trim();
      }
      final m = result.manifest;
      if (result.signatureVerified && m != null) {
        if (m.canonicalSiteUrl != null) {
          _verifiedCanonicalSiteUrl = m.canonicalSiteUrl;
        }
        if (m.issueTrackerUrl != null) {
          _verifiedIssueTrackerUrl = m.issueTrackerUrl;
        }
        if (m.statsEndpointUrl != null) {
          _verifiedStatsEndpointUrl = m.statsEndpointUrl;
        }
      }
      if (persistNeeded && _dataDir.isNotEmpty) {
        await _writePersistedSettings();
      }
    }
    return result;
  }
  FfiVisibilityMode _activeVisibility = FfiVisibilityMode.contacts;
  FfiVisibilityMode get activeVisibility => _activeVisibility;
  Timer? _visibilityRevertTimer;
  int? _everyoneExpiresAtMs;
  int _visibilitySecondsRemaining = 0;
  int get visibilitySecondsRemaining => _visibilitySecondsRemaining;
  final StreamController<FfiVisibilityMode> _visibilityController =
      StreamController<FfiVisibilityMode>.broadcast();
  Stream<FfiVisibilityMode> get visibilityStream => _visibilityController.stream;
  final StreamController<int> _visibilityCountdownController =
      StreamController<int>.broadcast();
  Stream<int> get visibilityCountdownStream =>
      _visibilityCountdownController.stream;
  String _androidThermalStatus = 'none';
  Timer? _androidThermalTimer;
  Timer? _clipboardSweepTimer;
  Timer? _ifaceWatchTimer;
  Timer? _ifaceReconcileTimer;
  final Set<String> _pendingReconfirmPeerIds = <String>{};
  bool _ifaceScanInFlight = false;
  List<FfiInterfaceInfo> _cachedInterfaces = const <FfiInterfaceInfo>[];
  String _lastWatchedIfaceSig = '';
  int _lastDiscoveryEpoch = 0;
  int _emptyPeerTicks = 0;
  FfiCoreError? _lastError;
  DateTime? _lastErrorAt;
  final Set<int> _declinedSessions = <int>{};
  final Set<int> _pairingSessions = <int>{};
  final Set<int> _terminalSessions = <int>{};
  final Set<int> _liveSessions = <int>{};
  final Map<int, bool> _userCancelledSessions = <int, bool>{};

  bool isPairingSession(int session) => _pairingSessions.contains(session);
  final Map<int, bool> _userCancelledForHistory = <int, bool>{};
  String? _localPeerIdHex;
  final Map<int, DateTime> _sessionStartTimes = <int, DateTime>{};
  final Map<int, DateTime> _sessionManifestTimes = <int, DateTime>{};
  final Map<int, DateTime> _sessionVerifyTimes = <int, DateTime>{};
  final Map<int, DateTime> _sessionEndTimes = <int, DateTime>{};
  final Map<int, List<String>> _sessionTargetAddrs = <int, List<String>>{};
  final Map<int, double> _sessionPeakSpeedMBps = <int, double>{};
  final Map<int, int> _sessionLastBytes = <int, int>{};
  final Map<int, int> _sessionTotalBytes = <int, int>{};
  final Map<int, int> _sessionFilesTotal = <int, int>{};
  final Map<int, int> _sessionFilesDone = <int, int>{};
  final Map<int, String> _sessionPeerNames = <int, String>{};
  final Map<int, List<String>> _sessionFileNames = <int, List<String>>{};
  final Map<int, String> _sessionDestDirs = <int, String>{};
  final Map<int, String> _sessionTransferMethod = <int, String>{};
  final Map<int, String> _sessionTransportMedium = <int, String>{};
  final Map<int, String> _sessionDiscoveredMedium = <int, String>{};
  final Map<int, int> _sessionConnectionCount = <int, int>{};
  final Map<int, int> _sessionRttMs = <int, int>{};
  final Map<int, List<TransferPathSnapshot>> _sessionPaths = <int, List<TransferPathSnapshot>>{};
  final Map<int, String> _sessionCollisionPolicy = <int, String>{};
  final Map<int, String> _sessionPeerDeviceClass = <int, String>{};
  final Map<int, String> _sessionPeerDeviceOs = <int, String>{};
  final Map<int, String> _sessionPeerIdShort = <int, String>{};
  final Map<int, bool> _sessionHasExecutables = <int, bool>{};
  final Map<int, bool> _sessionIsClipboard = <int, bool>{};
  final Map<int, bool> _sessionAutoCopyClipboard = <int, bool>{};
  final Map<int, ReceivedClipboardMediaEvent> _recentClipboardMedia =
      <int, ReceivedClipboardMediaEvent>{};
  final Map<int, String> _sessionPeerIds = <int, String>{};
  final Map<int, FfiCoreError> _sessionErrors = <int, FfiCoreError>{};
  final Map<String, FfiPeerInfo> _peersByAddr = <String, FfiPeerInfo>{};
  final Map<String, FfiPeerInfo> _peersByName = <String, FfiPeerInfo>{};
  final Map<String, FfiPeerInfo> _peersById = <String, FfiPeerInfo>{};
  final Map<String, List<String>> _cachedTrustedAddrs = {};
  String _lastTraySig = '';
  StreamSubscription<String>? _traySendClipboardSub;
  StreamSubscription<NotificationActionEvent>? _notifActionSub;
  StreamSubscription<QuickClipboardSendEvent>? _quickClipSendSub;
  String _lastAndroidPeerSyncSig = '';
  final Set<int> _recordedHistorySessions = <int>{};
  final Map<int, TransferRecord> _completedRecordsBySession = <int, TransferRecord>{};

  final StreamController<int> _engineRestartController =
      StreamController<int>.broadcast();
  final StreamController<ReceivedQuickTextEvent> _quickTextController =
      StreamController<ReceivedQuickTextEvent>.broadcast();
  final StreamController<ReceivedClipboardMediaEvent> _clipboardMediaController =
      StreamController<ReceivedClipboardMediaEvent>.broadcast();
  int _engineEpoch = 0;

  Stream<int> get engineRestartStream => _engineRestartController.stream;
  Stream<ReceivedQuickTextEvent> get quickTextStream => _quickTextController.stream;
  Stream<ReceivedClipboardMediaEvent> get clipboardMediaStream =>
      _clipboardMediaController.stream;

  void _resetSessionTracking() {
    _engineEpoch++;
    _activeTransferSessions.clear();
    _receiveSessions.clear();
    _declinedSessions.clear();
    _pairingSessions.clear();
    _terminalSessions.clear();
    _liveSessions.clear();
    _userCancelledSessions.clear();
    _userCancelledForHistory.clear();
    _sessionStartTimes.clear();
    _sessionManifestTimes.clear();
    _sessionVerifyTimes.clear();
    _sessionEndTimes.clear();
    _sessionTargetAddrs.clear();
    _sessionPeakTrackers.clear();
    _sessionTimelines.clear();
    _sessionWifiTelemetry.clear();
    _sessionPeakSpeedMBps.clear();
    _sessionLastBytes.clear();
    _sessionTotalBytes.clear();
    _sessionFilesTotal.clear();
    _sessionFilesDone.clear();
    _sessionPeerNames.clear();
    _sessionFileNames.clear();
    _sessionDestDirs.clear();
    _sessionTransferMethod.clear();
    _sessionTransportMedium.clear();
    _sessionDiscoveredMedium.clear();
    _sessionConnectionCount.clear();
    _sessionRttMs.clear();
    _sessionPaths.clear();
    _sessionCollisionPolicy.clear();
    _sessionIsClipboard.clear();
    _sessionAutoCopyClipboard.clear();
    _sessionPeerIds.clear();
    _sessionPeerDeviceClass.clear();
    _sessionPeerDeviceOs.clear();
    _sessionPeerIdShort.clear();
    _sessionHasExecutables.clear();
    _sessionErrors.clear();
    _lastError = null;
    _lastErrorAt = null;
    _recordedHistorySessions.clear();
    _completedRecordsBySession.clear();
    _recentClipboardMedia.clear();
    _recentQuickTexts.clear();
    _savedClipboardPathsBySession.clear();
    _copiedClipboardImageSessions.clear();
    _savedClipboardController.add(const <int, String>{});
    if (!_recentClipboardMediaController.isClosed) {
      _recentClipboardMediaController.add(const <int, ReceivedClipboardMediaEvent>{});
    }
    if (!_recentQuickTextsController.isClosed) {
      _recentQuickTextsController.add(const <int, ReceivedQuickTextEvent>{});
    }
    _syncTransferKeepAlive();
    _engineRestartController.add(_engineEpoch);
  }

  final StreamController<List<TransferRecord>> _historyController =
      StreamController<List<TransferRecord>>.broadcast();
  List<TransferRecord> _history = const <TransferRecord>[];

  List<TransferRecord> get transferHistory => _history;
  Stream<List<TransferRecord>> get historyStream => _historyController.stream;
  final Map<int, ReceivedQuickTextEvent> _recentQuickTexts = <int, ReceivedQuickTextEvent>{};
  final Map<int, String> _savedClipboardPathsBySession = <int, String>{};
  final Set<int> _copiedClipboardImageSessions = <int>{};

  Future<bool> copyClipboardImageForSession(int session, String fallbackPath) async {
    final candidates = <String>[];
    final saved = _savedClipboardPathsBySession[session];
    if (saved != null && saved.isNotEmpty && !isAndroidScopedStorageUri(saved)) {
      candidates.add(saved);
    }
    if (fallbackPath.isNotEmpty && !isAndroidScopedStorageUri(fallbackPath)) {
      candidates.add(fallbackPath);
    }
    final mediaPath = _recentClipboardMedia[session]?.filePath;
    if (mediaPath != null &&
        mediaPath.isNotEmpty &&
        !isAndroidScopedStorageUri(mediaPath)) {
      candidates.add(mediaPath);
    }
    String? targetPath;
    for (final c in candidates) {
      if (await File(c).exists()) {
        targetPath = c;
        break;
      }
    }
    if (targetPath == null) return false;
    final ok = await PeerBoltPlatformChannel.writeClipboardImage(targetPath);
    if (ok) {
      _copiedClipboardImageSessions.add(session);
    }
    return ok;
  }
  final StreamController<Map<int, String>> _savedClipboardController =
      StreamController<Map<int, String>>.broadcast();
  final StreamController<Map<int, ReceivedClipboardMediaEvent>>
      _recentClipboardMediaController =
      StreamController<Map<int, ReceivedClipboardMediaEvent>>.broadcast();
  final StreamController<Map<int, ReceivedQuickTextEvent>>
      _recentQuickTextsController =
      StreamController<Map<int, ReceivedQuickTextEvent>>.broadcast();

  Stream<Map<int, ReceivedClipboardMediaEvent>> get recentClipboardMediaStream =>
      _recentClipboardMediaController.stream;
  Map<int, ReceivedClipboardMediaEvent> get recentClipboardMediaMap =>
      Map<int, ReceivedClipboardMediaEvent>.unmodifiable(_recentClipboardMedia);

  Stream<Map<int, ReceivedQuickTextEvent>> get recentQuickTextsStream =>
      _recentQuickTextsController.stream;
  Map<int, ReceivedQuickTextEvent> get recentQuickTextsMap =>
      Map<int, ReceivedQuickTextEvent>.unmodifiable(_recentQuickTexts);

  Stream<Map<int, String>> get savedClipboardStream =>
      _savedClipboardController.stream;
  Map<int, String> get savedClipboardPaths =>
      Map<int, String>.unmodifiable(_savedClipboardPathsBySession);
  String? savedClipboardPathForSession(int session) =>
      _savedClipboardPathsBySession[session];

  void markClipboardSessionSaved(int session, String savedPath) {
    _savedClipboardPathsBySession[session] = savedPath;
    if (!_savedClipboardController.isClosed) {
      _savedClipboardController.add(Map<int, String>.unmodifiable(_savedClipboardPathsBySession));
    }
  }

  TransferRecord? recordForSession(int session) => _completedRecordsBySession[session];
  bool isClipboardSession(int session) => _sessionIsClipboard[session] == true;
  bool isDeclinedSession(int session) => _declinedSessions.contains(session);
  String? peerNameForSession(int session) => _sessionPeerNames[session];
  String? destDirForSession(int session) => _sessionDestDirs[session];
  List<String> fileNamesForSession(int session) =>
      _sessionFileNames[session] ?? const <String>[];
  String? collisionPolicyForSession(int session) => _sessionCollisionPolicy[session];
  FfiCoreError? errorForSession(int session) {
    final direct = _sessionErrors[session];
    if (direct != null) return direct;
    if (_lastError != null &&
        _lastErrorAt != null &&
        DateTime.now().difference(_lastErrorAt!) <= const Duration(seconds: 3)) {
      return _lastError;
    }
    return null;
  }
  ReceivedQuickTextEvent? recentQuickTextForSession(int session) =>
      _recentQuickTexts[session];
  ReceivedClipboardMediaEvent? recentClipboardMediaForSession(int session) =>
      _recentClipboardMedia[session];

  File get _historyFile => File('$_dataDir/history.json');

  Future<void> _loadTransferHistory() async {
    try {
      if (_dataDir.isNotEmpty && await _historyFile.exists()) {
        final raw = await _historyFile.readAsString();
        final decoded = PersistedFormats.decodeHistoryJson(raw);
        _history = decoded.records;
        _historyController.add(_history);
        if (decoded.migratedFromLegacy) {
          unawaited(_saveTransferHistory());
        }
      }
    } catch (e) {
      debugPrint('Failed loading history.json: $e');
    }
  }

  Future<void> _saveTransferHistory() async {
    if (_dataDir.isEmpty) return;
    try {
      await Directory(_dataDir).create(recursive: true);
      final encoded = PersistedFormats.encodeHistoryJson(_history);
      await _historyFile.writeAsString(encoded, flush: true);
    } catch (e) {
      debugPrint('Failed saving history.json: $e');
    }
  }

  Future<void> clearTransferHistory() async {
    _history = const <TransferRecord>[];
    _historyController.add(_history);
    await _saveTransferHistory();
  }

  Future<void> deleteHistoryRecord(String id) async {
    _history = _history.where((r) => r.id != id).toList();
    _historyController.add(_history);
    await _saveTransferHistory();
  }

  void _recordSessionHistory({
    required int session,
    required TransferStatus status,
    int? bytesTransferred,
    int? filesTransferred,
    int? durationMs,
    SessionCompletedEvent? completed,
  }) {
    if (!_recordedHistorySessions.add(session)) return;
    if (_declinedSessions.contains(session)) return;

    final end = _sessionEndTimes[session] ?? DateTime.now();
    final start = _sessionStartTimes[session] ?? _sessionManifestTimes[session];
    final rawWallMs = start != null ? end.difference(start).inMilliseconds : 0;
    final wallMs = rawWallMs < 0 ? 0 : rawWallMs;
    final finalDurationMs =
        (durationMs != null && durationMs > 0) ? durationMs : wallMs;

    final verifyAt = _sessionVerifyTimes[session];
    int? transferDurationMs;
    int? finalizeDurationMs;
    if (start != null && verifyAt != null) {
      final rawTransfer = verifyAt.difference(start).inMilliseconds;
      final rawFinalize = end.difference(verifyAt).inMilliseconds;
      if (rawTransfer > 0) {
        transferDurationMs = rawTransfer > finalDurationMs ? finalDurationMs : rawTransfer;
      }
      if (rawFinalize > 0) {
        finalizeDurationMs = rawFinalize;
      }
    }

    final bytes = bytesTransferred ?? (_sessionLastBytes[session] ?? 0);
    final totalBytes = _sessionTotalBytes[session] ?? bytes;
    final filesDone = filesTransferred ?? (_sessionFilesDone[session] ?? 0);

    final durationSecs = finalDurationMs / 1000.0;
    final tracker = _sessionPeakTrackers.remove(session);
    final peakCandidate = tracker?.peakMBps ?? (_sessionPeakSpeedMBps[session] ?? 0.0);
    final avgMBps = bytes == 0
        ? 0.0
        : ((durationSecs > 0.05)
            ? (bytes / kDecimalMegabyte) / durationSecs
            : peakCandidate);
    final peakMBps = peakCandidate > avgMBps ? peakCandidate : avgMBps;

    final isRecv = _receiveSessions.contains(session);
    final filesTotal = _sessionFilesTotal[session] ??
        (filesDone > 0 ? filesDone : (_sessionFileNames[session]?.length ?? 0));
    final err = status == TransferStatus.failed
        ? (_sessionErrors[session] ?? _lastError)
        : null;
    final method = _sessionTransferMethod[session] ??
        (isRecv ? 'Auto-Accepted' : 'Direct Transfer');
    final policy = _sessionCollisionPolicy[session] ??
        (isRecv ? _defaultCollisionPolicy.name : null);

    final record = TransferRecord(
      id: '${DateTime.now().millisecondsSinceEpoch}_$session',
      session: session,
      direction: isRecv ? TransferDirection.received : TransferDirection.sent,
      status: status,
      peerName: _sessionPeerNames[session] ?? 'Peer device',
      fileNames: _sessionFileNames[session] ?? const <String>[],
      fileCount: filesTransferred != null
          ? filesDone
          : (filesDone > 0 ? filesDone : (_sessionFileNames[session]?.length ?? 0)),
      bytesTransferred: bytes,
      totalBytes: totalBytes > 0 ? totalBytes : bytes,
      durationMs: finalDurationMs,
      avgSpeedMBps: avgMBps,
      peakSpeedMBps: peakMBps,
      transferDurationMs: transferDurationMs,
      transferSpeedMBps: (transferDurationMs != null && transferDurationMs > 0 && (bytes) > 0)
          ? ((bytes) / (transferDurationMs / 1000.0)) / 1000000.0
          : null,
      finalizeDurationMs: finalizeDurationMs,
      destDir: isRecv ? (_sessionDestDirs[session] ?? _activeDownloadDir) : null,
      timestamp: DateTime.now(),
      transferMethod: method,
      transportMedium: _sessionTransportMedium[session],
      discoveredMedium: _sessionDiscoveredMedium[session],
      connectionCount: _sessionConnectionCount[session],
      rttMs: _sessionRttMs[session],
      paths: _sessionPaths[session] ?? const <TransferPathSnapshot>[],
      collisionPolicy: policy,
      peerDeviceClass: _sessionPeerDeviceClass[session],
      peerDeviceOs: _sessionPeerDeviceOs[session],
      peerOsVersion: completed?.peerOsVersion,
      peerAppVersion: completed?.peerAppVersion,
      peerIdShort: _sessionPeerIdShort[session],
      localPlatform: Platform.operatingSystem,
      localOsVersion: _localOsVersion,
      localAppVersion: localAppVersion,
      skippedSymlinks: completed?.skippedSymlinks ?? 0,
      cipherSuite: completed?.cipherSuite,
      cryptoResolver: completed?.cryptoResolver,
      zstdUsed: completed?.zstdUsed,
      wireBytes: completed?.wireBytes,
      streamsPeak: completed?.streamsPeak,
      hashRetries: completed?.hashRetries,
      resumedBytes: completed?.resumedBytes,
      stageAttribution: completed?.stageAttribution,
      tcpStats: completed?.tcpStats,
      speedTimeline: _sessionTimelines.remove(session)?.samples ??
          const <SpeedTimelineSample>[],
      wifiTelemetry: _sessionWifiTelemetry.remove(session)?.toJson(),
      filesCompleted: filesDone,
      filesTotal: filesTotal,
      hasExecutables: _sessionHasExecutables[session],
      errorCode: err?.code,
      wireErrorCode: err?.wireCode,
      errorDetail: err?.detail,
    );

    _completedRecordsBySession[session] = record;
    _history = [record, ..._history].take(200).toList();
    _historyController.add(_history);
    unawaited(_saveTransferHistory());
    _emitOptInStatsForRecord(record);

    if (isRecv && status == TransferStatus.completed) {
      final isClip = _sessionIsClipboard[session] == true;
      if (Platform.isAndroid && !isClip) {
        unawaited(_indexReceivedMediaFiles(session, record.destDir));
      }
      unawaited(_handleCompletedReceiveClipboard(record, isClip: isClip));
    }
  }

  Future<void> _handleCompletedReceiveClipboard(
    TransferRecord record, {
    required bool isClip,
  }) async {
    final handledAsText = await _checkReceivedQuickText(record);
    if (!handledAsText && isClip) {
      await _checkReceivedClipboardMedia(record);
    }
  }

  Future<bool> _checkReceivedQuickText(TransferRecord record) async {
    try {
      final dest = record.destDir;
      if (dest == null || dest.isEmpty) return false;
      if (record.fileNames.length != 1) return false;
      final name = record.fileNames.first;
      final isClip = _sessionIsClipboard[record.session] == true;
      final isTextPayload = QuickTextHelper.isQuickTextFilename(name) ||
          (isClip && name.toLowerCase().endsWith('.txt'));
      if (!isTextPayload) return false;
      final file = File('$dest${Platform.pathSeparator}$name');
      if (!await file.exists()) return false;
      final stat = await file.stat();
      if (stat.size <= 0 || stat.size > QuickTextHelper.inlineAutoPopupMaxBytes) {
        return false;
      }
      final content = await file.readAsString();
      if (content.trim().isEmpty) return false;
      // Delete temporary .pbnote.txt immediately after reading so no temp text files linger.
      if (QuickTextHelper.isQuickTextFilename(name)) {
        try {
          await file.delete();
        } catch (_) {}
      }
      final engineFlag = _sessionAutoCopyClipboard[record.session];
      var peerTrusted = false;
      var peerAutoCopy = false;
      if (engineFlag == null && isClip) {
        final pid = _sessionPeerIds[record.session];
        if (pid != null && pid.isNotEmpty) {
          try {
            final match = listTrustedPeers().where((p) => p.peerIdHex == pid);
            if (match.isNotEmpty) {
              peerTrusted = match.first.trustLevel == FfiTrustLevel.trusted;
              peerAutoCopy = match.first.autoCopyClipboard;
            }
          } catch (_) {}
        }
      }
      final shouldAutoCopy = QuickTextHelper.shouldAutoCopyReceivedClipboard(
        engineAutoCopyFlag: engineFlag,
        isClipboardSession: isClip,
        peerIsTrusted: peerTrusted,
        peerAutoCopyClipboard: peerAutoCopy,
      );
      var didAutoCopy = false;
      if (shouldAutoCopy) {
        didAutoCopy = await PeerBoltPlatformChannel.writeClipboardText(content);
        if (didAutoCopy && _clipboardAutoClearSeconds > 0) {
          _scheduleClipboardAutoClear(content, _clipboardAutoClearSeconds);
        }
      }
      final qtEvent = ReceivedQuickTextEvent(
        session: record.session,
        senderName: record.peerName,
        text: content,
        urls: QuickTextHelper.extractUrls(content),
        filePath: file.path,
        autoCopied: didAutoCopy,
      );
      _recentQuickTexts[record.session] = qtEvent;
      if (_recentQuickTexts.length > 20) {
        _recentQuickTexts.remove(_recentQuickTexts.keys.first);
      }
      if (!_recentQuickTextsController.isClosed) {
        _recentQuickTextsController.add(
          Map<int, ReceivedQuickTextEvent>.unmodifiable(_recentQuickTexts),
        );
      }
      _quickTextController.add(qtEvent);
      return true;
    } catch (_) {
      // Best-effort Quick Text popup; file still remains safely in Downloads/staging
      return false;
    }
  }

  Future<void> _checkReceivedClipboardMedia(TransferRecord record) async {
    try {
      final dest = record.destDir;
      if (dest == null || dest.isEmpty) return;
      if (record.fileNames.isEmpty) return;
      final name = record.fileNames.first;
      final fullPath = '$dest${Platform.pathSeparator}$name';
      final file = File(fullPath);
      final fileExists = await file.exists();
      final dirExists = !fileExists && await Directory(fullPath).exists();
      if (!fileExists && !dirExists) return;
      final isImage = record.fileNames.length == 1 &&
          fileExists &&
          QuickTextHelper.isClipboardImageFilename(name);
      int sizeBytes;
      if (record.fileNames.length == 1 && fileExists) {
        final stat = await file.stat();
        if (stat.size <= 0) return;
        sizeBytes = stat.size;
      } else {
        sizeBytes = record.bytesTransferred > 0
            ? record.bytesTransferred
            : record.totalBytes;
      }
      // If non-image clipboard file(s) landed zero-copy directly in PeerBolt/,
      // mark the session as already saved so UI/notifications never duplicate-save it.
      bool isStagedInPending = false;
      try {
        final pendingDir = _bindings.clipboardPendingDir();
        isStagedInPending = pendingDir.isNotEmpty && dest.startsWith(pendingDir);
      } catch (_) {}
      if (!isStagedInPending) {
        markClipboardSessionSaved(record.session, fullPath);
      }
      var didAutoCopyImage = false;
      if (isImage) {
        final engineFlag = _sessionAutoCopyClipboard[record.session];
        var peerTrusted = false;
        var peerAutoCopy = false;
        if (engineFlag == null) {
          final pid = _sessionPeerIds[record.session];
          if (pid != null && pid.isNotEmpty) {
            try {
              final match = listTrustedPeers().where((p) => p.peerIdHex == pid);
              if (match.isNotEmpty) {
                peerTrusted = match.first.trustLevel == FfiTrustLevel.trusted;
                peerAutoCopy = match.first.autoCopyClipboard;
              }
            } catch (_) {}
          }
        }
        final shouldAutoCopy = QuickTextHelper.shouldAutoCopyReceivedClipboard(
          engineAutoCopyFlag: engineFlag,
          isClipboardSession: true,
          peerIsTrusted: peerTrusted,
          peerAutoCopyClipboard: peerAutoCopy,
        );
        if (shouldAutoCopy) {
          didAutoCopyImage =
              await PeerBoltPlatformChannel.writeClipboardImage(fullPath);
          if (didAutoCopyImage) {
            _copiedClipboardImageSessions.add(record.session);
          }
        }
      }
      final mediaEvent = ReceivedClipboardMediaEvent(
        session: record.session,
        senderName: record.peerName,
        fileName: name,
        filePath: fullPath,
        sizeBytes: sizeBytes,
        isImage: isImage,
        itemCount: record.fileNames.length,
        autoCopied: didAutoCopyImage,
      );
      _recentClipboardMedia[record.session] = mediaEvent;
      if (_recentClipboardMedia.length > 20) {
        _recentClipboardMedia.remove(_recentClipboardMedia.keys.first);
      }
      if (!_recentClipboardMediaController.isClosed) {
        _recentClipboardMediaController.add(
          Map<int, ReceivedClipboardMediaEvent>.unmodifiable(_recentClipboardMedia),
        );
      }
      _clipboardMediaController.add(mediaEvent);
    } catch (_) {
      // Best-effort clipboard media / non-text drop notification & preview
    }
  }

  /// Copies a staged ephemeral clipboard file into the user's Downloads directory
  /// and indexes it in Android MediaStore so it shows up in Gallery/Files.
  Future<String> saveStagedClipboardFileToDownloads({
    required String sourcePath,
    String? preferredFileName,
    int? session,
  }) async {
    if (session != null) {
      final existing = _savedClipboardPathsBySession[session];
      if (existing != null && await File(existing).exists()) {
        return existing;
      }
    }
    final bool savingToScopedAndroid =
        Platform.isAndroid && isAndroidScopedStorageUri(_activeDownloadDir);
    final String savedPath;
    if (savingToScopedAndroid) {
      final scopedUri = await PeerBoltPlatformChannel.saveStagedFileToScopedStorage(
        sourcePath: sourcePath,
        rootUri: _activeDownloadDir,
        preferredFileName: preferredFileName,
      );
      if (scopedUri == null || scopedUri.isEmpty) {
        throw StateError('Failed saving staged clipboard file to Android Scoped Storage');
      }
      savedPath = scopedUri;
    } else {
      savedPath = await QuickTextHelper.saveStagedFileToDirectory(
        sourcePath: sourcePath,
        destDir: _activeDownloadDir,
        preferredFileName: preferredFileName,
      );
    }
    var keepStagedForClipboardUri = false;
    if (session != null) {
      markClipboardSessionSaved(session, savedPath);
      final existingMedia = _recentClipboardMedia[session];
      // On Android Scoped Storage, savedPath is a content:// URI; keep filePath
      // pointing at the local staged file so Image.file previews and FileProvider
      // clipboard copies remain valid until TTL expiry.
      if (existingMedia != null && !isAndroidScopedStorageUri(savedPath)) {
        _recentClipboardMedia[session] = existingMedia.copyWith(filePath: savedPath);
        if (!_recentClipboardMediaController.isClosed) {
          _recentClipboardMediaController.add(
            Map<int, ReceivedClipboardMediaEvent>.unmodifiable(_recentClipboardMedia),
          );
        }
      }
      // On Android, the clipboard holds a FileProvider content:// URI pointing to the
      // backing file, so refresh it (or retain the staged copy on Scoped Storage) before
      // deleting clipboard_pending/. Desktop clipboards already hold the image bytes in RAM.
      final shouldRefreshClipboard = _copiedClipboardImageSessions.contains(session) ||
          (existingMedia?.isImage == true && existingMedia?.autoCopied == true);
      if (Platform.isAndroid && shouldRefreshClipboard) {
        if (isAndroidScopedStorageUri(savedPath)) {
          // Keep the app-private FileProvider backing file until TTL expiry so clipboard paste stays valid.
          keepStagedForClipboardUri = true;
        } else {
          await PeerBoltPlatformChannel.writeClipboardImage(savedPath);
        }
      }
    }
    // Remove temporary staged copy inside clipboard_pending once moved to PeerBolt/.
    if (!keepStagedForClipboardUri) {
      try {
        final pendingDir = _bindings.clipboardPendingDir();
        if (pendingDir.isNotEmpty &&
            sourcePath.startsWith(pendingDir) &&
            sourcePath != savedPath) {
          final staged = File(sourcePath);
          if (await staged.exists()) {
            await staged.delete();
          }
        }
      } catch (_) {}
    }
    if (Platform.isAndroid && !isAndroidScopedStorageUri(savedPath)) {
      unawaited(PeerBoltPlatformChannel.scanMediaFiles([savedPath]));
    }
    return savedPath;
  }

  Future<void> _indexReceivedMediaFiles(int session, String? destDir) async {
    final dirPath = (destDir != null && destDir.isNotEmpty) ? destDir : _activeDownloadDir;
    if (dirPath.isEmpty || isAndroidScopedStorageUri(dirPath)) return;
    try {
      final dir = Directory(dirPath);
      if (!await dir.exists()) return;
      final startCutoff = (_sessionStartTimes[session] ?? DateTime.now())
          .subtract(const Duration(seconds: 5));
      final rootNames = _sessionFileNames[session] ?? const <String>[];
      final pathsToScan = <String>[];

      for (final name in rootNames) {
        final full = '$dirPath${Platform.pathSeparator}$name';
        final entityType = await FileSystemEntity.type(full, followLinks: false);
        if (entityType == FileSystemEntityType.file) {
          pathsToScan.add(full);
        } else if (entityType == FileSystemEntityType.directory) {
          // Recursively collect nested files from received folders (#27)
          await for (final child
              in Directory(full).list(recursive: true, followLinks: false)) {
            if (child is File) {
              final base = child.path.split(Platform.pathSeparator).last;
              if (base.endsWith('.pbpart') || base == '.peerbolt.journal') continue;
              pathsToScan.add(child.path);
            }
          }
        }
      }

      if (pathsToScan.isEmpty) {
        await for (final entity in dir.list(recursive: true, followLinks: false)) {
          if (entity is File) {
            final base = entity.path.split(Platform.pathSeparator).last;
            if (base.endsWith('.pbpart') || base == '.peerbolt.journal') continue;
            final stat = await entity.stat();
            if (!stat.modified.isBefore(startCutoff)) {
              pathsToScan.add(entity.path);
            }
          }
        }
      }

      if (pathsToScan.isNotEmpty) {
        await PeerBoltPlatformChannel.scanMediaFiles(pathsToScan);
      }
    } catch (e) {
      debugPrint('MediaScanner indexing failed: $e');
    }
  }
  final Set<int> _receiveSessions = <int>{};

  String get activeDownloadDir => _activeDownloadDir;
  String get defaultDownloadDir => _defaultDownloadDir;
  String get activeDeviceName => _activeDeviceName;
  String get linkPreference => _linkPreference;
  SpeedUnit get speedUnit => _speedUnit;
  FfiCollisionPolicy get defaultCollisionPolicy => _defaultCollisionPolicy;
  bool get unredactedLogging => _unredactedLogging;
  bool get dimScreenWhileTransferring => _dimScreenWhileTransferring;
  bool get minimizeToTray => _minimizeToTray;
  bool get systemTrayAvailable => _systemTrayAvailable;
  bool get launchAtLogin => _launchAtLogin;
  int get clipboardAutoClearSeconds => _clipboardAutoClearSeconds;

  void _scheduleClipboardAutoClear(String copiedText, int seconds) {
    _clipboardAutoClearTimer?.cancel();
    if (seconds <= 0) return;
    _clipboardAutoClearTimer = Timer(Duration(seconds: seconds), () {
      unawaited(PeerBoltPlatformChannel.clearClipboardIfMatches(copiedText));
    });
  }
  String get androidThermalStatus => _androidThermalStatus;
  bool get isThermalThrottling =>
      _androidThermalStatus == 'severe' ||
      _androidThermalStatus == 'critical' ||
      _androidThermalStatus == 'emergency' ||
      _androidThermalStatus == 'shutdown';
  String get localPeerIdHex => _localPeerIdHex ?? '';
  static String formatShortPeerId(String peerIdHex) {
    final clean = peerIdHex.trim().toUpperCase();
    if (clean.length <= 8) return clean;
    return '${clean.substring(0, 4)}-${clean.substring(4, 8)}';
  }
  bool get hardwareKeyWrapActive =>
      _identityKeyHex != null && _identityKeyHex!.length == 64;
  bool get hasWrappedIdentityKeyFile =>
      _dataDir.isNotEmpty && File('$_dataDir/identity.key.wrapped').existsSync();
  bool get hasPlaintextIdentityKeyFile =>
      _dataDir.isNotEmpty && File('$_dataDir/identity.key').existsSync();
  String? _lastKeyWrapErrorCode;
  String? get lastKeyWrapErrorCode => _lastKeyWrapErrorCode;
  FfiCoreError? get lastError => _lastError;
  bool get hasActiveTransfers => _activeTransferSessions.isNotEmpty;
  Map<int, TransferRecord> get completedRecordsBySession =>
      Map<int, TransferRecord>.unmodifiable(_completedRecordsBySession);

  bool consumeDeclinedSession(int session) => _declinedSessions.remove(session);
  bool? consumeUserCancelledSession(int session) => _userCancelledSessions.remove(session);
  bool isReceiveSession(int session) => _receiveSessions.contains(session);

  AppSettings get currentSettings => AppSettings(
        deviceName: _activeDeviceName,
        downloadDir: _activeDownloadDir,
        defaultDownloadDir: _defaultDownloadDir,
        collisionPolicy: _defaultCollisionPolicy,
        linkPreference: _linkPreference,
        speedUnit: _speedUnit,
        unredactedLogging: _unredactedLogging,
        dimScreenWhileTransferring: _dimScreenWhileTransferring,
        minimizeToTray: _minimizeToTray,
        launchAtLogin: _launchAtLogin,
        clipboardAutoClearSeconds: _clipboardAutoClearSeconds,
        anonymousStatsEnabled: !isTelemetryCompiledOut && _anonymousStatsEnabled,
        anonymousStatsPromptDismissed:
            isTelemetryCompiledOut || _anonymousStatsPromptDismissed,
        autoUpdateCheckEnabled:
            !isUpdateCheckCompiledOut && _autoUpdateCheckEnabled,
        onboardingCompleted: _onboardingCompleted,
        localeCode: _localeCode,
        themeMode: _themeMode,
      );

  File get _settingsFile => File('$_dataDir/settings.json');

  Future<Map<String, dynamic>> _readPersistedSettings() async {
    try {
      if (_dataDir.isNotEmpty && await _settingsFile.exists()) {
        final raw = await _settingsFile.readAsString();
        final result = PersistedFormats.decodeSettingsJson(raw);
        if (result.migratedFromLegacy) {
          try {
            await _settingsFile.writeAsString(
              PersistedFormats.encodeSettingsJson(result.data),
              flush: true,
            );
          } catch (_) {}
        }
        return result.data;
      }
    } catch (e) {
      debugPrint('Failed reading settings.json: $e');
    }
    return const <String, dynamic>{};
  }

  Future<void> _writePersistedSettings() async {
    if (_dataDir.isEmpty) return;
    try {
      await Directory(_dataDir).create(recursive: true);
      final payload = PersistedFormats.encodeSettingsJson({
        'deviceName': _activeDeviceName,
        'downloadDir': _activeDownloadDir,
        if (_downloadDirBookmark != null && _downloadDirBookmark!.isNotEmpty)
          'downloadDirBookmark': _downloadDirBookmark,
        'collisionPolicy': _defaultCollisionPolicy.toJson(),
        'linkPreference': _linkPreference,
        'speedUnit': _speedUnit.toJson(),
        'unredactedLogging': _unredactedLogging,
        'dimScreenWhileTransferring': _dimScreenWhileTransferring,
        'minimizeToTray': _minimizeToTray,
        'launchAtLogin': _launchAtLogin,
        'clipboardAutoClearSeconds': _clipboardAutoClearSeconds,
        'anonymousStatsEnabled': _anonymousStatsEnabled,
        'anonymousStatsPromptDismissed': _anonymousStatsPromptDismissed,
        'autoUpdateCheckEnabled': _autoUpdateCheckEnabled,
        if (_lastUpdateCheckUtc != null)
          'lastUpdateCheckUtc': _lastUpdateCheckUtc!.toIso8601String(),
        if (_lastUpdateManifestEtag != null && _lastUpdateManifestEtag!.isNotEmpty)
          'lastUpdateManifestEtag': _lastUpdateManifestEtag,
        if (_verifiedCanonicalSiteUrl != null)
          'verifiedCanonicalSiteUrl': _verifiedCanonicalSiteUrl,
        if (_verifiedIssueTrackerUrl != null)
          'verifiedIssueTrackerUrl': _verifiedIssueTrackerUrl,
        if (_verifiedStatsEndpointUrl != null)
          'verifiedStatsEndpointUrl': _verifiedStatsEndpointUrl,
        'onboardingCompleted': _onboardingCompleted,
        'localeCode': _localeCode,
        'themeMode': _themeMode,
        'visibility': _activeVisibility.toJson(),
        if (_activeVisibility == FfiVisibilityMode.everyone &&
            _everyoneExpiresAtMs != null)
          'visibilityExpiresAtMs': _everyoneExpiresAtMs,
      });
      await _settingsFile.writeAsString(payload, flush: true);
    } catch (e) {
      debugPrint('Failed writing settings.json: $e');
    }
  }

  Future<String> _resolveDefaultDownloadDir({bool promptIfMissing = false}) async {
    final sep = Platform.pathSeparator;
    try {
      String dir;
      if (Platform.isAndroid) {
        final scopedDefault = await PeerBoltPlatformChannel.getDefaultScopedDownloadUri();
        if (scopedDefault != null && scopedDefault.isNotEmpty) {
          return scopedDefault;
        }
        final hasPerm = await PeerBoltPlatformChannel.hasStoragePermission();
        final publicDir = await PeerBoltPlatformChannel.getPublicDownloadsDir();
        if (hasPerm && publicDir != null && publicDir.isNotEmpty) {
          dir = normalizeDirPath(publicDir);
        } else {
          if (!hasPerm && promptIfMissing) {
            unawaited(PeerBoltPlatformChannel.requestStoragePermission());
          }
          final ext = await getExternalStorageDirectory();
          final base = ext ?? await getApplicationDocumentsDirectory();
          dir = normalizeDirPath('${base.path}${sep}PeerBolt');
        }
      } else if (Platform.isMacOS) {
        final publicDir = await PeerBoltPlatformChannel.getPublicDownloadsDir();
        if (publicDir != null && publicDir.isNotEmpty) {
          dir = publicDir;
        } else {
          final dl = await getDownloadsDirectory();
          final base = dl ?? await getApplicationDocumentsDirectory();
          dir = '${base.path}${sep}PeerBolt';
        }
      } else {
        final dl = await getDownloadsDirectory();
        if (dl != null) {
          dir = '${dl.path}${sep}PeerBolt';
        } else if (Platform.isLinux &&
            (Platform.environment['HOME']?.isNotEmpty ?? false)) {
          dir = '${Platform.environment['HOME']}${sep}Downloads${sep}PeerBolt';
        } else {
          final base = await getApplicationDocumentsDirectory();
          dir = '${base.path}${sep}PeerBolt';
        }
      }
      final cleanDir = normalizeDirPath(dir);
      await Directory(cleanDir).create(recursive: true);
      return cleanDir;
    } catch (_) {
      final fallback =
          normalizeDirPath('${Directory.systemTemp.path}${sep}PeerBoltReceived');
      await Directory(fallback).create(recursive: true);
      return fallback;
    }
  }

  static String _bytesToHex(List<int> bytes) =>
      bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

  Future<String?> _loadOrCreateHardwareWrappedIdentityKey() async {
    if (!Platform.isMacOS &&
        !Platform.isAndroid &&
        !Platform.isWindows &&
        !Platform.isLinux) {
      return null;
    }
    if (_dataDir.isEmpty) return null;

    final wrappedFile = File('$_dataDir/identity.key.wrapped');
    final legacyFile = File('$_dataDir/identity.key');

    try {
      await Directory(_dataDir).create(recursive: true);

      _lastKeyWrapErrorCode = null;
      if (await wrappedFile.exists()) {
        final rawWrapped = await wrappedFile.readAsString();
        final parsed = PersistedFormats.decodeWrappedIdentityFile(rawWrapped);
        if (parsed.unsupportedVersion) {
          _lastKeyWrapErrorCode = 'KEYWRAP_UNSUPPORTED_VERSION';
          debugPrint(
            'Unsupported identity.key.wrapped schemaVersion ${parsed.detectedVersion}; refusing to overwrite.',
          );
          return null;
        }
        final wrappedPayload = parsed.payload;
        if (wrappedPayload != null && wrappedPayload.isNotEmpty) {
          final unwrapRes =
              await PeerBoltPlatformChannel.unwrapIdentityKeyDetailed(wrappedPayload);
          final unwrapped = unwrapRes.keyHex;
          if (unwrapped != null && unwrapped.trim().length == 64) {
            if (parsed.migratedFromLegacy) {
              try {
                await wrappedFile.writeAsString(
                  PersistedFormats.encodeWrappedIdentityFile(wrappedPayload),
                  flush: true,
                );
              } catch (_) {}
            }
            if (await legacyFile.exists()) {
              try {
                await legacyFile.delete();
              } catch (_) {}
            }
            return unwrapped.trim().toLowerCase();
          }
          _lastKeyWrapErrorCode = (unwrapRes.errorCode != null && unwrapRes.errorCode!.isNotEmpty)
              ? unwrapRes.errorCode
              : 'KEYUNWRAP_ERROR';
          debugPrint(
            'Existing identity.key.wrapped could not be unwrapped by OS keyring '
            '($_lastKeyWrapErrorCode: ${unwrapRes.errorMessage}); '
            'refusing to overwrite or downgrade to plaintext.',
          );
          return null;
        }
      }

      String rawHex;
      if (await legacyFile.exists()) {
        final legacyBytes = await legacyFile.readAsBytes();
        final extracted = PersistedFormats.extractIdentityKeyHexFromFileBytes(legacyBytes);
        if (extracted != null) {
          rawHex = extracted;
        } else {
          final rng = Random.secure();
          rawHex = _bytesToHex(List<int>.generate(32, (_) => rng.nextInt(256)));
        }
      } else {
        final rng = Random.secure();
        rawHex = _bytesToHex(List<int>.generate(32, (_) => rng.nextInt(256)));
      }

      final wrapped = await PeerBoltPlatformChannel.wrapIdentityKey(rawHex);
      if (wrapped == null || wrapped.trim().isEmpty) {
        return null;
      }

      final verify = await PeerBoltPlatformChannel.unwrapIdentityKey(wrapped.trim());
      if (verify == null || verify.trim().toLowerCase() != rawHex.toLowerCase()) {
        debugPrint('Hardware KeyWrap round-trip verification failed; falling back to file key.');
        return null;
      }

      await wrappedFile.writeAsString(
        PersistedFormats.encodeWrappedIdentityFile(wrapped.trim()),
        flush: true,
      );
      if (await legacyFile.exists()) {
        try {
          await legacyFile.delete();
        } catch (_) {}
      }
      return rawHex;
    } catch (e) {
      debugPrint('Hardware KeyWrap startup warning: $e');
      return null;
    }
  }

  /// Explicitly resets this device's wrapped identity key and Android Keystore alias
  /// after user confirmation, preserving downloads, transfer history, and settings.
  Future<void> resetDeviceIdentity() async {
    if (_dataDir.isEmpty) {
      try {
        final support = await getApplicationSupportDirectory();
        _dataDir = support.path;
      } catch (_) {
        _dataDir = Directory.systemTemp.path;
      }
    }
    if (Platform.isAndroid) {
      final deleted = await PeerBoltPlatformChannel.deleteIdentityKeyWrapKey();
      if (!deleted) {
        throw StateError(
          'Could not remove the existing Android Keystore key (KEYWRAP_DELETE_ERROR)',
        );
      }
    }
    for (final name in const ['identity.key.wrapped', 'identity.key']) {
      final file = File('$_dataDir/$name');
      if (await file.exists()) {
        await file.delete();
      }
    }
    _identityKeyHex = null;
    _lastKeyWrapErrorCode = null;
  }

  Future<String?> _resolveLocalOsVersion() async {
    try {
      if (Platform.isAndroid) {
        return await PeerBoltPlatformChannel.getOsVersion() ?? 'Android';
      }
      if (Platform.isWindows) {
        final raw = Platform.operatingSystemVersion;
        final buildMatch = RegExp(r'Build\s+(\d+)', caseSensitive: false).firstMatch(raw);
        final build = buildMatch != null ? int.tryParse(buildMatch.group(1)!) : null;
        if (build != null) {
          return build >= 22000 ? 'Windows 11' : 'Windows 10';
        }
        return 'Windows';
      }
      if (Platform.isMacOS) {
        final raw = Platform.operatingSystemVersion;
        final verMatch = RegExp(r'Version\s+(\d+)', caseSensitive: false).firstMatch(raw);
        if (verMatch != null) {
          return 'macOS ${verMatch.group(1)}';
        }
        return 'macOS';
      }
      if (Platform.isLinux) {
        final f = File('/etc/os-release');
        if (await f.exists()) {
          String? name;
          String? versionId;
          for (final line in await f.readAsLines()) {
            if (line.startsWith('NAME=')) {
              name = line.substring(5).replaceAll('"', '').trim();
            } else if (line.startsWith('VERSION_ID=')) {
              versionId = line.substring(11).replaceAll('"', '').trim();
            }
          }
          if (name != null && name.isNotEmpty) {
            return (versionId != null && versionId.isNotEmpty) ? '$name $versionId' : name;
          }
        }
        return 'Linux';
      }
    } catch (_) {}
    return null;
  }

  /// Parses the active Noise crypto backend summary logged by the Rust engine at startup (#19).
  Map<String, String>? parseCryptoBackendSummary(dynamic diagData) {
    if (diagData is! List) return null;
    for (final item in diagData.reversed) {
      if (item is Map && item['message'] == 'crypto_backend') {
        final detail = item['detail'] as String?;
        if (detail == null || detail.isEmpty) continue;
        final out = <String, String>{};
        for (final token in detail.split(RegExp(r'\s+'))) {
          final eq = token.indexOf('=');
          if (eq > 0 && eq < token.length - 1) {
            out[token.substring(0, eq)] = token.substring(eq + 1);
          }
        }
        if (out.isNotEmpty) return out;
      }
    }
    return null;
  }

  Future<String> _resolveDefaultDeviceName() async {
    if (Platform.isAndroid) {
      final nativeName = await PeerBoltPlatformChannel.getDeviceName();
      if (nativeName != null && nativeName.isNotEmpty) {
        return nativeName;
      }
    }
    try {
      final host = Platform.localHostname.trim();
      if (host.isNotEmpty && host.toLowerCase() != 'localhost') {
        return host;
      }
    } catch (_) {}
    return Platform.isAndroid ? 'Android Device' : 'PeerBolt Device';
  }

  bool get isTelemetryCompiledOut {
    if (BrandConfig.telemetryCompiledOut) return true;
    try {
      return _bindings.isTelemetryCompiledOut();
    } catch (_) {
      return BrandConfig.telemetryCompiledOut;
    }
  }

  String get rollingLogPath =>
      _dataDir.isEmpty ? '' : '$_dataDir${Platform.pathSeparator}peerbolt.log';

  int get rollingLogTotalBytes {
    if (_dataDir.isEmpty) return 0;
    var total = 0;
    for (final p in [rollingLogPath, '$rollingLogPath.1']) {
      try {
        final f = File(p);
        if (f.existsSync()) total += f.lengthSync();
      } catch (_) {}
    }
    return total;
  }

  String get localOsVersion => _localOsVersion ?? Platform.operatingSystemVersion;

  void appendDiagnosticLog({
    required String level,
    required String message,
    int? session,
    String? detail,
  }) {
    if (!_initialized) return;
    try {
      _bindings.appendLog(
        level: level,
        message: message,
        session: session,
        detail: detail,
      );
    } catch (_) {}
  }

  void _emitOptInStatsForRecord(TransferRecord record) {
    if (isTelemetryCompiledOut || !_anonymousStatsEnabled) return;
    final eventName = switch (record.status) {
      TransferStatus.completed => 'transfer_completed',
      TransferStatus.failed => 'transfer_failed',
      TransferStatus.cancelled => 'transfer_cancelled',
      TransferStatus.paused => 'transfer_cancelled',
    };
    final evt = AnonymousStatsEvent(
      appVer: BrandConfig.appVersion,
      os: Platform.operatingSystem,
      event: eventName,
      errorCode: AnonymousStatsEvent.sanitizeErrorCode(
        record.errorCode,
        record.wireErrorCode,
      ),
      transport: AnonymousStatsEvent.normalizeTransport(
        record.transportMedium ?? record.discoveredMedium,
      ),
      sizeBucket: AnonymousStatsEvent.bucketSizeBytes(record.totalBytes),
      speedBucket: AnonymousStatsEvent.bucketSpeedMBps(record.avgSpeedMBps),
    );
    unawaited(_statsClient.sendIfAllowed(
      userOptedIn: _anonymousStatsEnabled,
      event: evt,
      endpointUrlOverride: effectiveStatsEndpointUrl,
    ));
  }

  String _bootEngineWithCurrentConfig() {
    try {
      _bindings.setUnredactedLogging(_unredactedLogging);
    } catch (_) {}
    final cfg = FfiEngineConfig(
      listenPort: 0,
      deviceName: _activeDeviceName,
      deviceClass: (Platform.isAndroid || Platform.isIOS) ? 'phone' : 'desktop',
      downloadDir: _activeDownloadDir,
      tempDir: _dataDir,
      visibility: _activeVisibility,
      defaultCollisionPolicy: _defaultCollisionPolicy,
      identityKeyHex: _identityKeyHex,
      localOsVersion: _localOsVersion,
      requireWrappedIdentity: Platform.isAndroid ||
          Platform.isWindows ||
          Platform.isLinux ||
          Platform.isMacOS,
    );
    final peerId = init(config: cfg);
    _resetSessionTracking();
    try {
      startDiscovery();
    } catch (e) {
      debugPrint('startDiscovery error: $e');
    }
    return peerId;
  }

  /// Resolves OS paths, loads persisted settings.json, detects real device name,
  /// acquires Android multicast lock, initializes the Rust engine, and starts discovery.
  Future<String> initWithDefaults() async {
    if (_initialized) return 'already_initialized';

    try {
      final support = await getApplicationSupportDirectory();
      _dataDir = support.path;
    } catch (_) {
      _dataDir = Directory.systemTemp.path;
    }

    _defaultDownloadDir = await _resolveDefaultDownloadDir();
    final saved = await _readPersistedSettings();

    String? savedDir = (saved['downloadDir'] as String?)?.trim();
    final savedBookmark = (saved['downloadDirBookmark'] as String?)?.trim();
    if (Platform.isMacOS && savedBookmark != null && savedBookmark.isNotEmpty) {
      final resolved =
          await PeerBoltPlatformChannel.resolveDirectoryBookmark(savedBookmark);
      final resolvedPath = (resolved?['path'] as String?)?.trim();
      final refreshedBookmark = (resolved?['bookmark'] as String?)?.trim();
      if (resolvedPath != null && resolvedPath.isNotEmpty) {
        savedDir = resolvedPath;
        _downloadDirBookmark = (refreshedBookmark != null && refreshedBookmark.isNotEmpty)
            ? refreshedBookmark
            : savedBookmark;
      }
    }

    final targetDir = resolveEffectiveDownloadDir(
      savedDir: savedDir,
      defaultDir: _defaultDownloadDir,
      isAndroid: Platform.isAndroid,
      isMacOS: Platform.isMacOS,
    );

    if (targetDir != _defaultDownloadDir) {
      if (isAndroidScopedStorageUri(targetDir)) {
        _activeDownloadDir = targetDir;
      } else {
        try {
          await Directory(targetDir).create(recursive: true);
          _activeDownloadDir = targetDir;
        } catch (_) {
          _activeDownloadDir = _defaultDownloadDir;
          _downloadDirBookmark = null;
        }
      }
    } else {
      _activeDownloadDir = _defaultDownloadDir;
      _downloadDirBookmark = null;
    }

    final savedName = (saved['deviceName'] as String?)?.trim();
    if (savedName != null && savedName.isNotEmpty && savedName != 'Android Phone') {
      _activeDeviceName = savedName;
    } else {
      _activeDeviceName = await _resolveDefaultDeviceName();
    }

    _defaultCollisionPolicy = FfiCollisionPolicy.fromJson(
      saved['collisionPolicy'],
    );
    _linkPreference = (saved['linkPreference'] as String?) ?? 'all';
    _speedUnit = SpeedUnit.fromJson(saved['speedUnit']);
    _unredactedLogging = (saved['unredactedLogging'] as bool?) ?? false;
    _dimScreenWhileTransferring = (saved['dimScreenWhileTransferring'] as bool?) ?? false;
    final defaultTray = Platform.isLinux || Platform.isWindows || Platform.isMacOS;
    _minimizeToTray = (saved['minimizeToTray'] as bool?) ?? defaultTray;
    _launchAtLogin = (saved['launchAtLogin'] as bool?) ?? false;
    final savedAutoClear = (saved['clipboardAutoClearSeconds'] as num?)?.toInt() ?? 0;
    _clipboardAutoClearSeconds = savedAutoClear < 0 ? 0 : savedAutoClear;
    if (defaultTray) {
      final nativeAutostart = await PeerBoltPlatformChannel.isLaunchAtLoginEnabled();
      if (saved['launchAtLogin'] == null) {
        _launchAtLogin = nativeAutostart;
      } else if (_launchAtLogin != nativeAutostart) {
        unawaited(PeerBoltPlatformChannel.setLaunchAtLogin(_launchAtLogin));
      }
    }
    _anonymousStatsEnabled = !BrandConfig.telemetryCompiledOut &&
        ((saved['anonymousStatsEnabled'] as bool?) ?? false);
    _anonymousStatsPromptDismissed = BrandConfig.telemetryCompiledOut ||
        ((saved['anonymousStatsPromptDismissed'] as bool?) ?? false);
    _autoUpdateCheckEnabled = !BrandConfig.updateCheckCompiledOut &&
        ((saved['autoUpdateCheckEnabled'] as bool?) ?? true);
    final rawLastCheck = (saved['lastUpdateCheckUtc'] as String?)?.trim();
    if (rawLastCheck != null && rawLastCheck.isNotEmpty) {
      _lastUpdateCheckUtc = DateTime.tryParse(rawLastCheck)?.toUtc();
    }
    final rawEtag = (saved['lastUpdateManifestEtag'] as String?)?.trim();
    if (rawEtag != null && rawEtag.isNotEmpty) {
      _lastUpdateManifestEtag = rawEtag;
    }
    _verifiedCanonicalSiteUrl =
        SafeHttp.sanitizePublicHttpsOrigin(saved['verifiedCanonicalSiteUrl']);
    _verifiedIssueTrackerUrl =
        SafeHttp.sanitizePublicHttpsUrl(saved['verifiedIssueTrackerUrl']);
    _verifiedStatsEndpointUrl =
        SafeHttp.sanitizePublicHttpsUrl(saved['verifiedStatsEndpointUrl']);
    _onboardingCompleted = (saved['onboardingCompleted'] as bool?) ?? false;
    _localeCode = (saved['localeCode'] as String?)?.trim().isNotEmpty == true
        ? (saved['localeCode'] as String).trim()
        : 'system';
    _themeMode = normalizeThemeId(saved['themeMode'] as String?);
    final resolvedVis = VisibilityPolicy.resolveInitial(saved);
    _activeVisibility = resolvedVis.mode;
    _everyoneExpiresAtMs = resolvedVis.expiresAtMs;
    _visibilitySecondsRemaining = resolvedVis.remainingSecs;
    _visibilityController.add(_activeVisibility);
    _visibilityCountdownController.add(_visibilitySecondsRemaining);
    if (_activeVisibility == FfiVisibilityMode.everyone &&
        _visibilitySecondsRemaining > 0 &&
        _everyoneExpiresAtMs != null) {
      _armEveryoneRevertTimer();
    }

    if (Platform.isAndroid) {
      await PeerBoltPlatformChannel.acquireMulticastLock();
    }

    _localOsVersion = await _resolveLocalOsVersion();
    _identityKeyHex = await _loadOrCreateHardwareWrappedIdentityKey();
    await _writePersistedSettings();
    await _loadTransferHistory();
    _syncDesktopTray();
    return _bootEngineWithCurrentConfig();
  }

  /// Persists updated settings and hot-restarts the engine when idle so device
  /// name and default receive directory take effect immediately.
  Future<bool> updateSettings({
    String? deviceName,
    String? downloadDir,
    String? downloadDirBookmark,
    bool clearDownloadDirBookmark = false,
    FfiCollisionPolicy? collisionPolicy,
    String? linkPreference,
    SpeedUnit? speedUnit,
    bool? unredactedLogging,
    bool? dimScreenWhileTransferring,
    bool? minimizeToTray,
    bool? launchAtLogin,
    int? clipboardAutoClearSeconds,
    bool? anonymousStatsEnabled,
    bool? anonymousStatsPromptDismissed,
    bool? autoUpdateCheckEnabled,
    bool? onboardingCompleted,
    String? localeCode,
    String? themeMode,
  }) async {
    bool needsEngineRestart = false;

    if (deviceName != null && deviceName.trim().isNotEmpty) {
      final clean = deviceName.trim();
      if (clean != _activeDeviceName) {
        _activeDeviceName = clean;
        needsEngineRestart = true;
      }
    }

    if (clearDownloadDirBookmark) {
      _downloadDirBookmark = null;
      unawaited(PeerBoltPlatformChannel.releaseDirectoryBookmark());
    } else if (downloadDirBookmark != null && downloadDirBookmark.isNotEmpty) {
      _downloadDirBookmark = downloadDirBookmark;
    }

    if (downloadDir != null && downloadDir.trim().isNotEmpty) {
      final rawDir = downloadDir.trim();
      final String cleanDir;
      if (isAndroidScopedStorageUri(rawDir)) {
        cleanDir = rawDir;
      } else {
        cleanDir = normalizeDirPath(rawDir);
        await Directory(cleanDir).create(recursive: true);
      }
      if (cleanDir != _activeDownloadDir) {
        _activeDownloadDir = cleanDir;
        needsEngineRestart = true;
      }
    }

    if (collisionPolicy != null && collisionPolicy != _defaultCollisionPolicy) {
      _defaultCollisionPolicy = collisionPolicy;
      needsEngineRestart = true;
    }
    if (linkPreference != null) {
      _linkPreference = linkPreference;
    }
    if (speedUnit != null) {
      _speedUnit = speedUnit;
    }
    if (unredactedLogging != null) {
      _unredactedLogging = unredactedLogging;
      try {
        _bindings.setUnredactedLogging(_unredactedLogging);
      } catch (_) {}
      appendDiagnosticLog(
        level: 'info',
        message: 'unredacted_logging_toggled',
        detail: 'enabled=$_unredactedLogging',
      );
    }
    if (dimScreenWhileTransferring != null) {
      _dimScreenWhileTransferring = dimScreenWhileTransferring;
      if (Platform.isAndroid && _transferKeepAliveActive) {
        unawaited(PeerBoltPlatformChannel.setAndroidScreenDimmed(_dimScreenWhileTransferring));
      } else if (Platform.isAndroid && !_dimScreenWhileTransferring) {
        unawaited(PeerBoltPlatformChannel.setAndroidScreenDimmed(false));
      }
    }
    if (minimizeToTray != null) {
      _minimizeToTray = minimizeToTray;
      _syncDesktopTray();
    }
    if (launchAtLogin != null) {
      _launchAtLogin = launchAtLogin;
      if (Platform.isLinux || Platform.isWindows || Platform.isMacOS) {
        unawaited(PeerBoltPlatformChannel.setLaunchAtLogin(_launchAtLogin));
      }
    }
    if (clipboardAutoClearSeconds != null) {
      _clipboardAutoClearSeconds =
          clipboardAutoClearSeconds < 0 ? 0 : clipboardAutoClearSeconds;
      if (_clipboardAutoClearSeconds == 0) {
        _clipboardAutoClearTimer?.cancel();
        _clipboardAutoClearTimer = null;
      }
    }
    if (anonymousStatsEnabled != null) {
      _anonymousStatsEnabled = !isTelemetryCompiledOut && anonymousStatsEnabled;
      _anonymousStatsPromptDismissed = true;
    }
    if (anonymousStatsPromptDismissed != null) {
      _anonymousStatsPromptDismissed = anonymousStatsPromptDismissed;
    }
    if (autoUpdateCheckEnabled != null) {
      _autoUpdateCheckEnabled = !isUpdateCheckCompiledOut && autoUpdateCheckEnabled;
    }
    if (onboardingCompleted != null) {
      _onboardingCompleted = onboardingCompleted;
    }
    if (localeCode != null && localeCode.trim().isNotEmpty) {
      _localeCode = localeCode.trim().toLowerCase();
    }
    if (themeMode != null && themeMode.trim().isNotEmpty) {
      _themeMode = normalizeThemeId(themeMode);
    }

    await _writePersistedSettings();

    if (needsEngineRestart && _initialized && _activeTransferSessions.isEmpty) {
      try {
        _initialized = false;
        _bootEngineWithCurrentConfig();
      } catch (e) {
        debugPrint('Engine re-init after settings change warning: $e');
      }
      return true;
    }
    return !needsEngineRestart;
  }

  final Set<int> _activeTransferSessions = <int>{};
  bool _transferKeepAliveActive = false;
  Timer? _androidFgsStartTimer;
  bool _androidFgsStarted = false;
  int _lastAndroidNotifUpdateMs = 0;
  StreamSubscription<({int session, bool deletePartial})>? _androidNotifCancelSub;

  void _cacheDiscoveredPeer(FfiPeerInfo peer) {
    for (final addr in peer.addresses) {
      _peersByAddr[addr] = peer;
      final host = addr.split(':').first;
      if (host.isNotEmpty) {
        _peersByAddr[host] = peer;
      }
    }
    if (peer.displayName.trim().isNotEmpty) {
      _peersByName[peer.displayName.trim().toLowerCase()] = peer;
    }
    final incomingHosts = peer.addresses
        .map((a) => a.split(':').first)
        .where((h) => h.isNotEmpty && h != '127.0.0.1' && h != '::1')
        .toSet();
    final staleKeys = _peersById.entries.where((e) {
      if (e.key == peer.peerIdHex) return false;
      final existing = e.value;
      if (peer.trustedPeerIdHex != null &&
          peer.trustedPeerIdHex!.isNotEmpty &&
          existing.trustedPeerIdHex == peer.trustedPeerIdHex) {
        return true;
      }
      return incomingHosts.isNotEmpty &&
          existing.addresses.any((a) => incomingHosts.contains(a.split(':').first));
    }).map((e) => e.key).toList();
    for (final k in staleKeys) {
      _peersById.remove(k);
      _pendingReconfirmPeerIds.remove(k);
    }
    if (peer.isTrusted && peer.addresses.isNotEmpty) {
      final cacheKey = (peer.trustedPeerIdHex != null && peer.trustedPeerIdHex!.isNotEmpty)
          ? peer.trustedPeerIdHex!
          : peer.peerIdHex;
      final prevCached = _cachedTrustedAddrs[cacheKey];
      if (prevCached == null || prevCached.join(',') != peer.addresses.join(',')) {
        _cachedTrustedAddrs[cacheKey] = List<String>.from(peer.addresses);
        unawaited(_persistCachedTrustedAddrs());
      }
    }
    final prev = _peersById[peer.peerIdHex];
    _peersById[peer.peerIdHex] = peer;
    _pendingReconfirmPeerIds.remove(peer.peerIdHex);
    if (peer.isTrusted || (prev != null && prev.isTrusted)) {
      _syncDesktopTray();
    }
    _syncAndroidTrustedPeers();
  }

  void _handleTransferLifecycle(FfiEngineEvent event) {
    if (event is PeerFoundEvent) {
      _cacheDiscoveredPeer(event.peer);
    } else if (event is PeerUpdatedEvent) {
      _cacheDiscoveredPeer(event.peer);
    } else if (event is PeerLostEvent) {
      _pendingReconfirmPeerIds.remove(event.peerIdHex);
      final removed = _peersById.remove(event.peerIdHex);
      if (removed != null && removed.isTrusted) {
        _syncDesktopTray();
      }
      if (removed != null) {
        _syncAndroidTrustedPeers();
      }
    } else if (event is ErrorEvent) {
      _lastError = event.error;
      _lastErrorAt = DateTime.now();
      for (final activeSession in {..._activeTransferSessions, ..._liveSessions}) {
        _sessionErrors[activeSession] = event.error;
      }
    } else if (event is PeerPairedEvent) {
      _pairingSessions.add(event.session);
      _terminalSessions.add(event.session);
      _liveSessions.remove(event.session);
      _activeTransferSessions.remove(event.session);
      _syncTransferKeepAlive();
    } else if (event is SasReadyEvent) {
      if (event.peerName.trim().isNotEmpty) {
        _sessionPeerNames[event.session] = event.peerName.trim();
      }
      if (event.peerId.length >= 8) {
        _sessionPeerIdShort[event.session] = event.peerId.substring(0, 8);
      }
    } else if (event is IncomingOfferEvent) {
      _receiveSessions.add(event.session);
      _sessionPeerNames[event.session] = event.senderName;
      _sessionFileNames[event.session] = event.roots;
      _sessionTotalBytes[event.session] = event.totalBytes;
      _sessionFilesTotal[event.session] = event.totalFiles;
      _sessionTransferMethod[event.session] =
          event.isClipboard ? 'Clipboard Drop' : 'Incoming Offer';
      _sessionHasExecutables[event.session] = event.hasExecutables;
      _sessionIsClipboard[event.session] = event.isClipboard;
      if (event.peerId.isNotEmpty) _sessionPeerIds[event.session] = event.peerId;
      final knownPeer = _peersByName[event.senderName.trim().toLowerCase()];
      if (knownPeer != null) {
        _sessionDiscoveredMedium[event.session] = knownPeer.linkClass.displayName;
        _sessionPeerDeviceClass[event.session] = knownPeer.deviceClass;
        if (knownPeer.deviceOs != null && knownPeer.deviceOs!.isNotEmpty) {
          _sessionPeerDeviceOs[event.session] = knownPeer.deviceOs!;
        }
        if (knownPeer.peerIdHex.length >= 8) {
          _sessionPeerIdShort[event.session] = knownPeer.peerIdHex.substring(0, 8);
        }
      }
    } else if (event is SessionStateEvent) {
      if (event.peerDeviceClass != null && event.peerDeviceClass!.isNotEmpty) {
        _sessionPeerDeviceClass[event.session] = event.peerDeviceClass!;
      }
      if (event.peerDeviceOs != null && event.peerDeviceOs!.isNotEmpty) {
        _sessionPeerDeviceOs[event.session] = event.peerDeviceOs!;
      }
      if (event.state == FfiSessionState.manifest &&
          event.detail != null &&
          event.detail!.startsWith('{')) {
        try {
          final parsed = jsonDecode(event.detail!);
          if (parsed is Map<String, dynamic> && parsed['auto_accept'] == true) {
            _receiveSessions.add(event.session);
            final pName = parsed['peer_name'] as String?;
            if (pName != null && pName.trim().isNotEmpty) {
              _sessionPeerNames[event.session] = pName.trim();
            }
            final pid = parsed['peer_id'] as String?;
            if (pid != null && pid.isNotEmpty) _sessionPeerIds[event.session] = pid;
            if (pid != null && pid.length >= 8) {
              _sessionPeerIdShort[event.session] = pid.substring(0, 8);
            }
            final roots = (parsed['root_names'] as List<dynamic>?)
                ?.map((e) => e.toString())
                .toList();
            if (roots != null && roots.isNotEmpty) {
              _sessionFileNames[event.session] = roots;
            }
            final bytesEst = (parsed['bytes_est'] as num?)?.toInt() ?? 0;
            if (bytesEst > 0) {
              _sessionTotalBytes[event.session] = bytesEst;
            }
            final filesEst = (parsed['files_est'] as num?)?.toInt() ?? 0;
            if (filesEst > 0) {
              _sessionFilesTotal[event.session] = filesEst;
            }
            final isClip = parsed['is_clipboard'] == true;
            final autoCopy = parsed['auto_copy'] == true;
            final customDest = parsed['dest_dir'] as String?;
            _sessionIsClipboard[event.session] = isClip;
            _sessionAutoCopyClipboard[event.session] = autoCopy;
            _sessionTransferMethod[event.session] =
                isClip ? 'Auto-Accepted Clipboard' : 'Auto-Accepted (Trusted)';
            _sessionDestDirs[event.session] =
                (customDest != null && customDest.isNotEmpty)
                    ? customDest
                    : _activeDownloadDir;
          }
        } catch (_) {
          // Non-JSON detail; ignore
        }
      }
      if (event.state == FfiSessionState.connecting &&
          (event.detail?.toLowerCase().contains('pair') ?? false)) {
        _pairingSessions.add(event.session);
      }
      switch (event.state) {
        case FfiSessionState.connecting:
        case FfiSessionState.handshaking:
        case FfiSessionState.waitingForSas:
        case FfiSessionState.waitingForAccept:
          _liveSessions.add(event.session);
          break;
        case FfiSessionState.manifest:
          _liveSessions.add(event.session);
          _sessionManifestTimes.putIfAbsent(event.session, () => DateTime.now());
          _activeTransferSessions.add(event.session);
          _syncTransferKeepAlive();
          break;
        case FfiSessionState.streaming:
          _sessionStartTimes.putIfAbsent(event.session, () => DateTime.now());
          _activeTransferSessions.add(event.session);
          _syncTransferKeepAlive();
          break;
        case FfiSessionState.verifying:
          // Mark end of pure wire streaming so History records both honest end-to-end
          // Avg Speed (durationMs) and pure Network Speed (transferDurationMs) + Saving time.
          _sessionVerifyTimes.putIfAbsent(event.session, () => DateTime.now());
          _activeTransferSessions.add(event.session);
          _syncTransferKeepAlive();
          break;
        case FfiSessionState.reconnecting:
          _activeTransferSessions.add(event.session);
          _syncTransferKeepAlive();
          break;
        case FfiSessionState.paused:
          _activeTransferSessions.remove(event.session);
          _syncTransferKeepAlive();
          break;
        case FfiSessionState.completed:
          _terminalSessions.add(event.session);
          _liveSessions.remove(event.session);
          _sessionEndTimes.putIfAbsent(event.session, () => DateTime.now());
          _activeTransferSessions.remove(event.session);
          _syncTransferKeepAlive();
          break;
        case FfiSessionState.cancelled:
          _terminalSessions.add(event.session);
          _liveSessions.remove(event.session);
          _sessionEndTimes.putIfAbsent(event.session, () => DateTime.now());
          _activeTransferSessions.remove(event.session);
          _syncTransferKeepAlive();
          final delFlag = _userCancelledForHistory.remove(event.session);
          if (!_pairingSessions.contains(event.session)) {
            _recordSessionHistory(
              session: event.session,
              status: delFlag == false ? TransferStatus.paused : TransferStatus.cancelled,
            );
          }
          break;
        case FfiSessionState.failed:
          _terminalSessions.add(event.session);
          _liveSessions.remove(event.session);
          _sessionEndTimes.putIfAbsent(event.session, () => DateTime.now());
          _activeTransferSessions.remove(event.session);
          _syncTransferKeepAlive();
          if (!_sessionErrors.containsKey(event.session)) {
            final detail = event.detail?.trim();
            final freshLast = (_lastError != null &&
                    _lastErrorAt != null &&
                    DateTime.now().difference(_lastErrorAt!) <= const Duration(seconds: 3))
                ? _lastError
                : null;
            if (detail != null && detail.isNotEmpty) {
              final sameDetail = freshLast != null &&
                  (freshLast.detail?.trim() == detail);
              _sessionErrors[event.session] = FfiCoreError(
                code: sameDetail ? freshLast.code : 'SESSION_FAILED',
                wireCode: sameDetail ? freshLast.wireCode : null,
                retryable: sameDetail ? freshLast.retryable : false,
                messageKey: sameDetail ? freshLast.messageKey : 'error.session.failed',
                detail: detail,
              );
            } else if (freshLast != null) {
              _sessionErrors[event.session] = freshLast;
            }
          }
          final localPrivacyRejected = isLocalPrivacyRejectionError(
            _sessionErrors[event.session],
            stateDetail: event.detail,
          );
          if (!_pairingSessions.contains(event.session) && !localPrivacyRejected) {
            _recordSessionHistory(
              session: event.session,
              status: TransferStatus.failed,
            );
          }
          break;
      }
    } else if (event is SessionCompletedEvent) {
      if (event.peerDeviceClass != null && event.peerDeviceClass!.isNotEmpty) {
        _sessionPeerDeviceClass[event.session] = event.peerDeviceClass!;
      }
      if (event.peerDeviceOs != null && event.peerDeviceOs!.isNotEmpty) {
        _sessionPeerDeviceOs[event.session] = event.peerDeviceOs!;
      }
      if (event.filesTotal != null && event.filesTotal! > 0) {
        _sessionFilesTotal[event.session] = event.filesTotal!;
      }
      if (event.bytesTotal != null && event.bytesTotal! > 0) {
        _sessionTotalBytes[event.session] = event.bytesTotal!;
      }
      _terminalSessions.add(event.session);
      _liveSessions.remove(event.session);
      _sessionEndTimes.putIfAbsent(event.session, () => DateTime.now());
      _activeTransferSessions.remove(event.session);
      _syncTransferKeepAlive();
      if (event.success) {
        final targetAddrs = _sessionTargetAddrs[event.session];
        final pid = _sessionPeerIds[event.session];
        if (targetAddrs != null && targetAddrs.isNotEmpty) {
          String? cacheKey = (pid != null && pid.isNotEmpty) ? pid : null;
          if (cacheKey == null) {
            final pName = (_sessionPeerNames[event.session] ?? '').trim().toLowerCase();
            if (pName.isNotEmpty) {
              try {
                final m = listTrustedPeers()
                    .where((p) => p.displayName.trim().toLowerCase() == pName);
                if (m.isNotEmpty) cacheKey = m.first.peerIdHex;
              } catch (_) {}
            }
          }
          if (cacheKey != null) {
            cachePeerAddresses(cacheKey, targetAddrs);
          }
        }
      }
      _recordSessionHistory(
        session: event.session,
        status: event.success ? TransferStatus.completed : TransferStatus.failed,
        bytesTransferred: event.bytesTransferred,
        filesTransferred: event.filesTransferred,
        durationMs: event.durationMs,
        completed: event,
      );
    }
  }

  void _syncTransferKeepAlive() {
    final shouldBeActive = _activeTransferSessions.isNotEmpty;
    if (shouldBeActive == _transferKeepAliveActive) return;
    _transferKeepAliveActive = shouldBeActive;

    if (!shouldBeActive && Platform.isAndroid) {
      _androidThermalTimer?.cancel();
      _androidThermalTimer = null;
      _androidThermalStatus = 'none';
      _bindings.setThermalState(0);
      unawaited(PeerBoltPlatformChannel.setAndroidScreenDimmed(false));
      unawaited(PeerBoltPlatformChannel.clearPickerCache());
    }

    if (shouldBeActive) {
      unawaited(WakelockPlus.enable().catchError((_) {}));
      if (Platform.isAndroid) {
        if (_dimScreenWhileTransferring) {
          unawaited(PeerBoltPlatformChannel.setAndroidScreenDimmed(true));
        }
        _androidThermalTimer?.cancel();
        _androidThermalTimer = Timer.periodic(const Duration(seconds: 5), (_) async {
          final status = await PeerBoltPlatformChannel.getAndroidThermalStatus();
          if (status != _androidThermalStatus) {
            _androidThermalStatus = status;
            final level = switch (status.toLowerCase()) {
              'severe' || 'critical' || 'emergency' || 'shutdown' => 3,
              'moderate' => 2,
              'light' => 1,
              _ => 0,
            };
            _bindings.setThermalState(level);
            if (isThermalThrottling) {
              _engineEventsController.add(
                WarningEvent(
                  message:
                      'Device temperature is $status — slowing transfer to protect battery and thermals.',
                ),
              );
            }
          }
        });
        // Notifications are requested up-front in the #42b onboarding wizard
        // instead of interrupting active transfers with ad-hoc OS popups.
        _androidFgsStartTimer?.cancel();
        _androidFgsStartTimer = Timer(const Duration(milliseconds: 400), () {
          if (!_transferKeepAliveActive || _androidFgsStarted) return;
          _androidFgsStarted = true;
          _lastAndroidNotifUpdateMs = 0;
          final primarySession =
              _activeTransferSessions.isNotEmpty ? _activeTransferSessions.first : 0;
          unawaited(
            PeerBoltPlatformChannel.startForegroundTransferService(
              title: '${BrandConfig.appName} Transfer Active',
              content: 'Transferring files...',
              session: primarySession,
            ),
          );
        });
      }
    } else {
      _androidFgsStartTimer?.cancel();
      _androidFgsStartTimer = null;
      unawaited(WakelockPlus.disable().catchError((_) {}));
      if (Platform.isAndroid) {
        _androidFgsStarted = false;
        if (_activeVisibility != FfiVisibilityMode.hidden) {
          unawaited(PeerBoltPlatformChannel.startStandbyDiscoveryService());
        } else {
          unawaited(PeerBoltPlatformChannel.stopForegroundTransferService());
        }
      }
    }
  }

  bool _isSelfDiscoveredPeer(FfiPeerInfo peer) {
    if (_localPeerIdHex != null && _localPeerIdHex!.isNotEmpty) {
      if (peer.peerIdHex == _localPeerIdHex ||
          peer.trustedPeerIdHex == _localPeerIdHex) {
        return true;
      }
    }
    final ownPort = localPort;
    if (ownPort > 0 && peer.addresses.isNotEmpty) {
      try {
        final ownIps = <String>{};
        final cached = _cachedInterfaces;
        for (final iface in cached) {
          for (final ip in iface.ipAddresses) {
            ownIps.add(ip.split('/').first);
          }
          for (final cidr in iface.ipv4Cidrs) {
            ownIps.add(cidr.split('/').first);
          }
        }
        for (final addr in peer.addresses) {
          final lastColon = addr.lastIndexOf(':');
          if (lastColon <= 0) continue;
          final host = addr.substring(0, lastColon).replaceAll('[', '').replaceAll(']', '');
          final port = int.tryParse(addr.substring(lastColon + 1));
          if (port == ownPort && (host == '127.0.0.1' || host == '::1' || ownIps.contains(host))) {
            return true;
          }
        }
      } catch (_) {}
    }
    return false;
  }

  void _pollEngineEvents() {
    while (true) {
      try {
        final event = _bindings.pollNextEvent();
        if (event == null) break;
        if (event is PeerFoundEvent && _isSelfDiscoveredPeer(event.peer)) continue;
        if (event is PeerUpdatedEvent && _isSelfDiscoveredPeer(event.peer)) continue;
        _handleTransferLifecycle(event);
        _engineEventsController.add(event);
      } catch (e, st) {
        debugPrint('Error polling engine event: $e\n$st');
        break;
      }
    }
  }

  void _pollProgressTick() {
    try {
      final tick = _bindings.latestProgressTick();
      if (tick != null) {
        final tickIsTerminal = tick.state == FfiSessionState.completed ||
            tick.state == FfiSessionState.cancelled ||
            tick.state == FfiSessionState.failed;
        if (_pairingSessions.contains(tick.session) ||
            (_terminalSessions.contains(tick.session) && !tickIsTerminal)) {
          return;
        }
        if (tick.state == FfiSessionState.streaming) {
          _sessionStartTimes.putIfAbsent(tick.session, () => DateTime.now());
        } else if (tick.state == FfiSessionState.manifest) {
          _sessionManifestTimes.putIfAbsent(tick.session, () => DateTime.now());
        } else if (tick.state == FfiSessionState.verifying) {
          _sessionVerifyTimes.putIfAbsent(tick.session, () => DateTime.now());
        }
        if (tick.bytesDone > 0) {
          _sessionLastBytes[tick.session] = tick.bytesDone;
        }
        if (tick.bytesTotal > 0) {
          _sessionTotalBytes[tick.session] = tick.bytesTotal;
        }
        if (tick.filesDone > 0) {
          _sessionFilesDone[tick.session] = tick.filesDone;
        }
        if (tick.filesTotal > 0) {
          _sessionFilesTotal[tick.session] = tick.filesTotal;
        }
        final spd = tick.speedMBps;
        if (_sessionPeakTrackers.length > 32 &&
            !_sessionPeakTrackers.containsKey(tick.session)) {
          _sessionPeakTrackers.remove(_sessionPeakTrackers.keys.first);
        }
        final tracker = _sessionPeakTrackers.putIfAbsent(
          tick.session,
          () => PeakSpeedWindowTracker(useSmoothedRate: true),
        );
        if (tick.state == FfiSessionState.streaming && tick.bytesDone > 0) {
          tracker.addSample(
            timestampMs: DateTime.now().millisecondsSinceEpoch,
            bytesDone: tick.bytesDone,
            emaSpeedMBps: spd,
          );
          // Assign directly (never max-latch against pre-warmup fallbacks) so once
          // the 3.0 s warmup completes, early TCP-buffer bursts are cleanly discarded.
          _sessionPeakSpeedMBps[tick.session] = tracker.peakMBps;
        }
        if (_sessionTimelines.length > 32 &&
            !_sessionTimelines.containsKey(tick.session)) {
          _sessionTimelines.remove(_sessionTimelines.keys.first);
        }
        final timelineTracker = _sessionTimelines.putIfAbsent(
          tick.session,
          SpeedTimelineTracker.new,
        );
        final activeStreams = tick.paths.isNotEmpty
            ? tick.paths.fold<int>(0, (sum, p) => sum + p.connections)
            : (_sessionConnectionCount[tick.session] ?? 1);
        final nowTickMs = DateTime.now().millisecondsSinceEpoch;
        if (Platform.isAndroid && (nowTickMs - _lastWifiPollMs) >= 1000) {
          _lastWifiPollMs = nowTickMs;
          final sId = tick.session;
          PeerBoltPlatformChannel.getAndroidWifiInfo().then((info) {
            _latestWifiTelemetry = info;
            if (info != null) {
              _sessionWifiTelemetry[sId] = info;
            }
            if (!_wifiTelemetryController.isClosed) {
              _wifiTelemetryController.add(info);
            }
          });
        }
        final cachedWifi = _sessionWifiTelemetry[tick.session] ?? _latestWifiTelemetry;
        if (timelineTracker.recordTick(
          timestampMs: nowTickMs,
          speedMBps: spd,
          streams: activeStreams < 1 ? 1 : activeStreams,
          rssiDbm: cachedWifi?.rssiDbm,
          linkSpeedMbps: cachedWifi?.linkSpeedMbps,
        )) {
          _timelineController.add((
            session: tick.session,
            samples: timelineTracker.samples,
          ));
        }
        if (tick.paths.isNotEmpty) {
          final totalConns =
              tick.paths.fold<int>(0, (sum, p) => sum + p.connections);
          _sessionConnectionCount[tick.session] = totalConns;
          _sessionTransportMedium[tick.session] = tick.paths.first.class_.displayName;
          final rtts = tick.paths.map((p) => p.rttMs).where((r) => r >= 0).toList();
          if (rtts.isNotEmpty) {
            rtts.sort();
            _sessionRttMs[tick.session] = rtts.first;
          }
          _sessionPaths[tick.session] = tick.paths
              .map(
                (p) => TransferPathSnapshot(
                  linkClass: p.class_.displayName,
                  connections: p.connections,
                  rttMs: p.rttMs,
                  speedBps: p.speedBps,
                ),
              )
              .toList();
        }
        final isTerminalTick = tick.state == FfiSessionState.completed ||
            tick.state == FfiSessionState.cancelled ||
            tick.state == FfiSessionState.failed;
        if (isTerminalTick) {
          if (_activeTransferSessions.remove(tick.session)) {
            _syncTransferKeepAlive();
          }
        } else if (Platform.isAndroid &&
            _androidFgsStarted &&
            _activeTransferSessions.contains(tick.session)) {
          final nowMs = DateTime.now().millisecondsSinceEpoch;
          if (nowMs - _lastAndroidNotifUpdateMs >= 1000) {
            _lastAndroidNotifUpdateMs = nowMs;
            final notif = buildTransferNotification(
              session: tick.session,
              isReceiving: _receiveSessions.contains(tick.session),
              peerName: _sessionPeerNames[tick.session],
              bytesDone: tick.bytesDone,
              bytesTotal: tick.bytesTotal > 0
                  ? tick.bytesTotal
                  : (_sessionTotalBytes[tick.session] ?? 0),
              speedMBps: tick.speedMBps,
              filesDone: tick.filesDone,
              filesTotal: tick.filesTotal > 0
                  ? tick.filesTotal
                  : (_sessionFilesTotal[tick.session] ?? 0),
              speedUnit: _speedUnit,
            );
            unawaited(
              PeerBoltPlatformChannel.updateForegroundTransferNotification(
                title: notif.title,
                content: notif.content,
                progress: notif.progress,
                max: notif.max,
                indeterminate: notif.indeterminate,
                session: notif.session,
              ),
            );
          }
        }
        _progressTickController.add(tick);
      }
    } catch (e) {
      debugPrint('Error polling progress tick: $e');
    }
  }

  // --- API Proxy Calls ---

  void startDiscovery() => _bindings.startDiscovery();
  void stopDiscovery() => _bindings.stopDiscovery();

  void restartDiscovery() {
    if (!_initialized) return;
    try { stopDiscovery(); } catch (_) {}
    try { startDiscovery(); } catch (_) {}
  }
  String _trayStatusLabelForVisibility(FfiVisibilityMode mode) {
    switch (mode) {
      case FfiVisibilityMode.everyone:
        return 'PeerBolt — Visible (Everyone)';
      case FfiVisibilityMode.contacts:
        return 'PeerBolt — Trusted Only';
      case FfiVisibilityMode.hidden:
        return 'PeerBolt — Hidden';
    }
  }

  File? _cachedTrustedAddrsFile() {
    try {
      final parent = File(clipboardPendingDir()).parent;
      return File('${parent.path}${Platform.pathSeparator}trusted_addrs_v1.json');
    } catch (_) {
      return null;
    }
  }

  Future<void> _loadCachedTrustedAddrs() async {
    try {
      final file = _cachedTrustedAddrsFile();
      if (file == null || !await file.exists()) return;
      final raw = await file.readAsString();
      if (raw.isEmpty) return;
      final decoded = jsonDecode(raw) as Map<String, dynamic>;
      decoded.forEach((k, v) {
        if (v is List) {
          final addrs = v.whereType<String>().where((s) => s.isNotEmpty).toList();
          if (addrs.isNotEmpty) _cachedTrustedAddrs[k] = addrs;
        }
      });
      _syncDesktopTray();
    } catch (_) {}
  }

  Future<void> _persistCachedTrustedAddrs() async {
    try {
      final file = _cachedTrustedAddrsFile();
      if (file == null) return;
      await file.writeAsString(jsonEncode(_cachedTrustedAddrs));
    } catch (_) {}
  }

  List<String> cachedAddrsForPeer(String peerIdHex) =>
      List<String>.unmodifiable(_cachedTrustedAddrs[peerIdHex] ?? const <String>[]);

  void cachePeerAddresses(String peerIdHex, List<String> addrs) {
    final cleaned = addrs.where((a) => a.trim().isNotEmpty).toSet().toList();
    if (peerIdHex.isEmpty || cleaned.isEmpty) return;
    final prev = _cachedTrustedAddrs[peerIdHex];
    if (prev != null && prev.join(',') == cleaned.join(',')) return;
    _cachedTrustedAddrs[peerIdHex] = cleaned;
    unawaited(_persistCachedTrustedAddrs());
    _syncDesktopTray();
    _syncAndroidTrustedPeers(force: true);
  }

  void _syncDesktopTray() {
    if (!(Platform.isLinux || Platform.isWindows || Platform.isMacOS)) return;
    final trayPeers = _peersById.values
        .where((p) => p.isTrusted && p.addresses.isNotEmpty)
        .toList()
      ..sort((a, b) => a.displayName.toLowerCase().compareTo(b.displayName.toLowerCase()));
    final seenTrustedIds = <String>{};
    final clipboardPeers = <Map<String, String>>[];
    for (final p in trayPeers) {
      final key = (p.trustedPeerIdHex != null && p.trustedPeerIdHex!.isNotEmpty)
          ? p.trustedPeerIdHex!
          : p.peerIdHex;
      seenTrustedIds.add(key);
      clipboardPeers.add({'peerId': key, 'displayName': p.displayName});
    }
    try {
      final cachedOffline = listTrustedPeers()
          .where((tp) =>
              tp.trustLevel == FfiTrustLevel.trusted &&
              !seenTrustedIds.contains(tp.peerIdHex) &&
              (_cachedTrustedAddrs[tp.peerIdHex]?.isNotEmpty ?? false))
          .toList()
        ..sort((a, b) => a.displayName.toLowerCase().compareTo(b.displayName.toLowerCase()));
      for (final tp in cachedOffline) {
        clipboardPeers.add({
          'peerId': tp.peerIdHex,
          'displayName': '${tp.displayName} (last seen)',
        });
      }
    } catch (_) {}
    final statusLabel = _trayStatusLabelForVisibility(_activeVisibility);
    final traySig = '$_minimizeToTray|$statusLabel|${clipboardPeers.map((e) => '${e['peerId']}:${e['displayName']}').join(',')}';
    if (traySig == _lastTraySig) return;
    _lastTraySig = traySig;
    unawaited(() async {
      final available = await PeerBoltPlatformChannel.configureSystemTray(
        enabled: _minimizeToTray,
        statusLabel: statusLabel,
        clipboardPeers: clipboardPeers,
      );
      _systemTrayAvailable = available;
    }());
  }

  FfiPeerInfo? findOnlinePeerById(String peerId, {String? fallbackName}) {
    final direct = _peersById[peerId];
    if (direct != null && direct.addresses.isNotEmpty) return direct;
    for (final p in _peersById.values) {
      if (p.addresses.isEmpty) continue;
      if (p.trustedPeerIdHex == peerId || p.peerIdHex == peerId) return p;
    }
    final name = fallbackName?.trim().toLowerCase();
    if (name != null && name.isNotEmpty) {
      for (final p in _peersById.values) {
        if (p.addresses.isNotEmpty && p.isTrusted && p.displayName.trim().toLowerCase() == name) {
          return p;
        }
      }
    }
    return null;
  }

  void syncAndroidShortcutsNow() => _syncAndroidTrustedPeers(force: true);

  void _syncAndroidTrustedPeers({bool force = false}) {
    if (!Platform.isAndroid || !_initialized) return;
    try {
      final trusted = listTrustedPeers()
          .where((p) => p.trustLevel == FfiTrustLevel.trusted)
          .toList();
      final payload = <TrustedPeerSyncMap>[];
      final sigParts = <String>[];
      final matchedOnlineKeys = <String>{};
      for (final tp in trusted) {
        final found = findOnlinePeerById(tp.peerIdHex, fallbackName: tp.displayName);
        final hasCached = (_cachedTrustedAddrs[tp.peerIdHex]?.isNotEmpty == true);
        final reachable = found != null || hasCached;
        final displayLabel =
            (found == null && hasCached) ? '${tp.displayName} (last IP)' : tp.displayName;
        if (found != null) matchedOnlineKeys.add(found.peerIdHex);
        payload.add(<String, Object>{
          'peerId': tp.peerIdHex,
          'name': displayLabel,
          'online': reachable,
          'trusted': true,
        });
        sigParts.add('T:${tp.peerIdHex}:$displayLabel:$reachable');
      }
      for (final p in _peersById.values) {
        if (p.addresses.isEmpty || matchedOnlineKeys.contains(p.peerIdHex)) continue;
        final label = p.displayName.trim().isNotEmpty ? p.displayName.trim() : 'Nearby Device';
        payload.add(<String, Object>{
          'peerId': p.peerIdHex,
          'name': label,
          'online': true,
          'trusted': p.isTrusted,
        });
        sigParts.add('N:${p.peerIdHex}:$label:${p.isTrusted}');
      }
      final sig = sigParts.join('|');
      if (!force && sig == _lastAndroidPeerSyncSig) return;
      _lastAndroidPeerSyncSig = sig;
      unawaited(PeerBoltPlatformChannel.syncAndroidTrustedPeers(payload));
    } catch (_) {}
  }

  Future<int?> sendPendingPayloadToPeer({
    required PendingSharePayload payload,
    required FfiPeerInfo peer,
    bool isClipboard = false,
  }) async {
    int? lastSession;
    if (payload.paths.isNotEmpty || payload.fdRefs.isNotEmpty) {
      final fdItems = payload.fdRefs.isNotEmpty
          ? await PeerBoltPlatformChannel.detachStagedFds(payload.fdTokens)
          : const <FfiFdSourceItem>[];
      lastSession = sendFiles(
        targetAddrs: peer.addresses,
        paths: payload.paths,
        fdItems: fdItems,
        peerName: peer.displayName,
        isClipboard: isClipboard,
      );
    } else if (payload.memoryBlobs.isNotEmpty) {
      for (final blob in payload.memoryBlobs) {
        lastSession = sendMemoryBlob(
          targetAddrs: peer.addresses,
          name: blob.name,
          bytes: blob.bytes,
          mtimeNs: blob.mtimeNs == 0 ? null : blob.mtimeNs,
          peerName: peer.displayName,
          isClipboard: true,
        );
      }
    } else if (payload.hasText) {
      final trimmed = payload.sharedText!.trim();
      final bytes = Uint8List.fromList(utf8.encode(trimmed));
      final filename = QuickTextHelper.buildTieredTextFilename(DateTime.now(), bytes.length);
      lastSession = sendMemoryBlob(
        targetAddrs: peer.addresses,
        name: filename,
        bytes: bytes,
        peerName: peer.displayName,
        isClipboard: true,
      );
    }
    return lastSession;
  }

  Future<int?> sendPendingPayloadToAddrs({
    required PendingSharePayload payload,
    required List<String> targetAddrs,
    required String peerName,
    String? qrUri,
    bool isClipboard = false,
  }) async {
    int? lastSession;
    if (payload.paths.isNotEmpty || payload.fdRefs.isNotEmpty) {
      final fdItems = payload.fdRefs.isNotEmpty
          ? await PeerBoltPlatformChannel.detachStagedFds(payload.fdTokens)
          : const <FfiFdSourceItem>[];
      lastSession = sendFiles(
        targetAddrs: qrUri != null ? const <String>[] : targetAddrs,
        paths: payload.paths,
        fdItems: fdItems,
        qrUri: qrUri,
        peerName: peerName,
        isClipboard: isClipboard,
      );
    } else if (payload.memoryBlobs.isNotEmpty) {
      for (final blob in payload.memoryBlobs) {
        lastSession = sendMemoryBlob(
          targetAddrs: qrUri != null ? const <String>[] : targetAddrs,
          name: blob.name,
          bytes: blob.bytes,
          mtimeNs: blob.mtimeNs == 0 ? null : blob.mtimeNs,
          qrUri: qrUri,
          peerName: peerName,
          isClipboard: true,
        );
      }
    } else if (payload.hasText) {
      final trimmed = payload.sharedText!.trim();
      final bytes = Uint8List.fromList(utf8.encode(trimmed));
      final filename = QuickTextHelper.buildTieredTextFilename(DateTime.now(), bytes.length);
      lastSession = sendMemoryBlob(
        targetAddrs: qrUri != null ? const <String>[] : targetAddrs,
        name: filename,
        bytes: bytes,
        qrUri: qrUri,
        peerName: peerName,
        isClipboard: true,
      );
    }
    return lastSession;
  }

  Future<List<String>> _localIpv4HintsForPairingCode() async {
    final out = <String>[];
    final seenIps = <String>{};
    try {
      for (final iface in scanInterfaces()) {
        if (iface.isExcluded) continue;
        final source = iface.ipv4Cidrs.isNotEmpty ? iface.ipv4Cidrs : iface.ipAddresses;
        for (final entry in source) {
          final ipOnly = entry.split('/').first;
          if (PairingCode.isUsableLanIpv4(ipOnly) && seenIps.add(ipOnly)) {
            out.add(entry);
          }
        }
      }
    } catch (_) {}
    if (out.isNotEmpty) return out;
    try {
      final ifaces = await NetworkInterface.list(
        includeLoopback: false,
        type: InternetAddressType.IPv4,
      );
      for (final nic in ifaces) {
        for (final addr in nic.addresses) {
          if (PairingCode.isUsableLanIpv4(addr.address) && seenIps.add(addr.address)) {
            out.add(addr.address);
          }
        }
      }
    } catch (_) {}
    return out;
  }

  Future<void> _sendClipboardByDirectInput({
    required String rawInput,
    required PendingSharePayload payload,
    required bool isClipboard,
  }) async {
    final raw = rawInput.trim();
    if (raw.isEmpty) return;

    final localIps = await _localIpv4HintsForPairingCode();
    final resolvedCode = PairingCode.resolveInput(raw, localIpv4Addrs: localIps);

    List<String> candidateAddrs = const <String>[];
    String? qrUri;
    if (resolvedCode != null) {
      qrUri = resolvedCode.qrUri;
      candidateAddrs = resolvedCode.targetAddrs;
      if (candidateAddrs.isEmpty && qrUri != null) {
        final qp = Uri.tryParse(qrUri)?.queryParameters;
        final ip = qp?['ip']?.trim();
        final port = qp?['port']?.trim() ?? qp?['p']?.trim() ?? '${PairingCode.basePort}';
        if (ip != null && ip.isNotEmpty) {
          candidateAddrs = <String>[ip.contains(':') ? '[$ip]:$port' : '$ip:$port'];
        }
      }
    } else if (PairingCode.isUsableLanIpv4(raw)) {
      candidateAddrs = <String>[
        '$raw:41330',
        '$raw:41331',
        '$raw:41332',
        '$raw:41333',
      ];
    } else if (raw.contains(':') && !raw.startsWith('127.')) {
      candidateAddrs = <String>[raw];
    }

    if (candidateAddrs.isEmpty && qrUri == null) {
      unawaited(PeerBoltPlatformChannel.showNotification(
        title: 'Invalid code or IP',
        body: 'Enter a 6-digit PIN (e.g. 084-073), PB- code, peerbolt:// URI, or LAN IP:port.',
      ));
      return;
    }

    try {
      String peerName = raw;
      List<String> sendAddrs = candidateAddrs;
      if (candidateAddrs.isNotEmpty) {
        final probe = await probePeer(targetAddrs: candidateAddrs, timeoutMs: 3500);
        if (probe.resolvedAddr.isNotEmpty) {
          sendAddrs = <String>[probe.resolvedAddr];
        }
        final probedName = probe.displayName?.trim() ?? '';
        if (probedName.isNotEmpty) peerName = probedName;
      }
      await sendPendingPayloadToAddrs(
        payload: payload,
        targetAddrs: sendAddrs,
        peerName: peerName,
        qrUri: qrUri,
        isClipboard: isClipboard,
      );
    } catch (e) {
      unawaited(PeerBoltPlatformChannel.showNotification(
        title: 'Clipboard send failed',
        body: formatUserFacingError(e),
      ));
    }
  }

  Future<void> _handleQuickClipboardSend(QuickClipboardSendEvent ev) async {
    if (ev.peerId.startsWith('code:') || ev.peerId.startsWith('addr:')) {
      final raw = ev.peerId.substring(5).trim();
      await _sendClipboardByDirectInput(
        rawInput: raw,
        payload: ev.payload,
        isClipboard: ev.isClipboard,
      );
      return;
    }
    String? fallbackName;
    try {
      final match = listTrustedPeers().where((p) => p.peerIdHex == ev.peerId);
      if (match.isNotEmpty) fallbackName = match.first.displayName;
    } catch (_) {}
    final peer = findOnlinePeerById(ev.peerId, fallbackName: fallbackName);
    final cachedAddrs = _cachedTrustedAddrs[ev.peerId];
    final targetAddrs = (peer != null && peer.addresses.isNotEmpty)
        ? peer.addresses
        : (cachedAddrs ?? const <String>[]);
    if (targetAddrs.isEmpty) {
      unawaited(PeerBoltPlatformChannel.showNotification(
        title: 'Device offline',
        body: 'Selected trusted device is no longer reachable on the local network.',
      ));
      return;
    }
    try {
      await sendPendingPayloadToAddrs(
        payload: ev.payload,
        targetAddrs: targetAddrs,
        peerName: peer?.displayName ?? fallbackName ?? 'Trusted Peer',
        isClipboard: ev.isClipboard,
      );
    } catch (e) {
      unawaited(PeerBoltPlatformChannel.showNotification(
        title: 'Clipboard send failed',
        body: formatUserFacingError(e),
      ));
    }
  }

  Future<void> _handleTraySendClipboard(String peerIdHex) async {
    if (peerIdHex.startsWith('code:') || peerIdHex.startsWith('addr:')) {
      final raw = peerIdHex.substring(5).trim();
      if (raw.isEmpty) return;
      final rich = await PeerBoltPlatformChannel.readRichClipboard();
      final payload = rich.toPendingSharePayload();
      if (rich.isEmpty || payload == null || payload.isEmpty) {
        unawaited(PeerBoltPlatformChannel.showNotification(
          title: 'Clipboard empty',
          body: 'Copy text, an image, or files before sending from the tray.',
        ));
        return;
      }
      await _sendClipboardByDirectInput(
        rawInput: raw,
        payload: payload,
        isClipboard: true,
      );
      return;
    }
    final onlinePeer = findOnlinePeerById(peerIdHex);
    final cachedAddrs = _cachedTrustedAddrs[peerIdHex];
    final targetAddrs = (onlinePeer != null && onlinePeer.addresses.isNotEmpty)
        ? onlinePeer.addresses
        : (cachedAddrs ?? const <String>[]);
    if (targetAddrs.isEmpty) {
      unawaited(PeerBoltPlatformChannel.showNotification(
        title: 'Peer offline',
        body: 'Selected device is no longer reachable on the local network.',
      ));
      return;
    }
    var peerDisplayName = onlinePeer?.displayName ?? 'Trusted Peer';
    if (onlinePeer == null) {
      try {
        final match = listTrustedPeers().where((p) => p.peerIdHex == peerIdHex);
        if (match.isNotEmpty) peerDisplayName = match.first.displayName;
      } catch (_) {}
    }
    final rich = await PeerBoltPlatformChannel.readRichClipboard();
    if (rich.isEmpty) {
      unawaited(PeerBoltPlatformChannel.showNotification(
        title: 'Clipboard empty',
        body: 'Copy text, an image, or files before sending from the tray.',
      ));
      return;
    }
    final payload = rich.toPendingSharePayload();
    if (payload == null) return;
    try {
      if (payload.paths.isNotEmpty) {
        sendFiles(
          targetAddrs: targetAddrs,
          paths: payload.paths,
          peerName: peerDisplayName,
          isClipboard: true,
        );
      } else if (payload.memoryBlobs.isNotEmpty) {
        for (final blob in payload.memoryBlobs) {
          sendMemoryBlob(
            targetAddrs: targetAddrs,
            name: blob.name,
            bytes: blob.bytes,
            mtimeNs: blob.mtimeNs == 0 ? null : blob.mtimeNs,
            peerName: peerDisplayName,
            isClipboard: true,
          );
        }
      } else if (payload.hasText) {
        final trimmed = payload.sharedText!.trim();
        final bytes = Uint8List.fromList(utf8.encode(trimmed));
        if (bytes.length > QuickTextHelper.maxBytes) {
          unawaited(PeerBoltPlatformChannel.showNotification(
            title: 'Clipboard too large',
            body: 'Clipboard text exceeds the 1 MB Quick Text limit.',
          ));
          return;
        }
        final filename =
            QuickTextHelper.buildTieredTextFilename(DateTime.now(), bytes.length);
        sendMemoryBlob(
          targetAddrs: targetAddrs,
          name: filename,
          bytes: bytes,
          peerName: peerDisplayName,
          isClipboard: true,
        );
      }
      unawaited(PeerBoltPlatformChannel.showNotification(
        title: 'Sending clipboard to $peerDisplayName',
        body: payload.summaryLabel,
      ));
    } catch (e) {
      unawaited(PeerBoltPlatformChannel.showNotification(
        title: 'Clipboard send failed',
        body: formatUserFacingError(e),
      ));
    }
  }

  Future<void> refreshDiscoveryOnResume() async {
    if (!_initialized) return;
    if (Platform.isAndroid && _activeTransferSessions.isEmpty && _activeVisibility != FfiVisibilityMode.hidden) {
      unawaited(PeerBoltPlatformChannel.startStandbyDiscoveryService());
    }
    if (Platform.isAndroid) {
      try {
        await PeerBoltPlatformChannel.acquireMulticastLock();
      } catch (_) {}
    }
    if (_peersById.isEmpty && _activeVisibility != FfiVisibilityMode.hidden) {
      restartDiscovery();
    } else {
      try {
        startDiscovery();
      } catch (_) {}
    }
  }

  Future<void> _handleNotificationAction(NotificationActionEvent ev) async {
    if (!_initialized) return;
    switch (ev.actionId) {
      case 'accept':
        if (ev.session > 0) {
          // Never 1-tap accept offers containing executables from a notification.
          if (_sessionHasExecutables[ev.session] == true) break;
          final (ok, destDir) = await prepareReceiveDir(ev.session);
          if (ok) {
            acceptOffer(session: ev.session, destDir: destDir, policy: _defaultCollisionPolicy);
          }
        }
        break;
      case 'decline':
        if (ev.session > 0) declineOffer(ev.session, blockPeer: false);
        break;
      case 'sas_confirm':
        if (ev.session > 0) confirmSas(ev.session, true);
        break;
      case 'sas_reject':
        if (ev.session > 0) confirmSas(ev.session, false);
        break;
      case 'open_file':
        if (ev.session > 0) {
          final rec = _completedRecordsBySession[ev.session];
          final dir = rec?.destDir ?? _sessionDestDirs[ev.session] ?? _activeDownloadDir;
          final names = rec?.fileNames ?? _sessionFileNames[ev.session] ?? const <String>[];
          if (dir.isNotEmpty && names.length == 1) {
            if (Platform.isAndroid && isAndroidScopedStorageUri(dir)) {
              final opened = await PeerBoltPlatformChannel.openScopedFile(
                rootUri: dir,
                relativePath: names.first,
              );
              if (opened) break;
            } else {
              final candidate = '$dir${Platform.pathSeparator}${names.first}';
              if (await File(candidate).exists()) {
                unawaited(PeerBoltPlatformChannel.openFile(candidate));
                break;
              }
            }
          }
          if (dir.isNotEmpty) {
            unawaited(PeerBoltPlatformChannel.openFolder(dir));
          }
        }
        break;
      case 'open_folder':
        if (ev.session > 0) {
          final rec = _completedRecordsBySession[ev.session];
          final dir = rec?.destDir ?? _sessionDestDirs[ev.session] ?? _activeDownloadDir;
          if (dir.isNotEmpty) {
            unawaited(PeerBoltPlatformChannel.openFolder(dir));
          }
        }
        break;
      case 'open_link':
        final qt = _recentQuickTexts[ev.session];
        final url = (qt != null && qt.urls.isNotEmpty) ? qt.urls.first : null;
        if (url != null && url.isNotEmpty) {
          unawaited(PeerBoltPlatformChannel.openUrl(url));
        }
        break;
      case 'copy_clip':
        final media = _recentClipboardMedia[ev.session];
        if (media != null && media.isImage) {
          unawaited(copyClipboardImageForSession(ev.session, media.filePath));
        }
        break;
      case 'open_clip':
        final media = _recentClipboardMedia[ev.session];
        if (media != null) {
          final targetPath = _savedClipboardPathsBySession[ev.session] ?? media.filePath;
          if (media.itemCount > 1) {
            unawaited(PeerBoltPlatformChannel.openFolder(File(targetPath).parent.path));
          } else if (await Directory(targetPath).exists()) {
            unawaited(PeerBoltPlatformChannel.openFolder(targetPath));
          } else {
            unawaited(PeerBoltPlatformChannel.openFile(targetPath));
          }
        }
        break;
      case 'save_clip':
        final media = _recentClipboardMedia[ev.session];
        if (media != null) {
          try {
            final alreadySaved = _savedClipboardPathsBySession[ev.session];
            if (alreadySaved != null && await File(alreadySaved).exists()) {
              break;
            }
            if (media.itemCount == 1 && await File(media.filePath).exists()) {
              final saved = await saveStagedClipboardFileToDownloads(
                sourcePath: media.filePath,
                preferredFileName: media.fileName,
                session: ev.session,
              );
              final savedName = saved.split(Platform.pathSeparator).last;
              unawaited(PeerBoltPlatformChannel.showNotification(
                title: 'Saved to Downloads',
                body: savedName,
                id: 56900 + (ev.session % 50),
              ));
            } else {
              final rec = _completedRecordsBySession[ev.session];
              final srcDir = rec?.destDir ?? File(media.filePath).parent.path;
              var savedCount = 0;
              if (rec != null) {
                for (final item in rec.fileNames) {
                  final candidate = File('$srcDir${Platform.pathSeparator}$item');
                  if (await candidate.exists()) {
                    await saveStagedClipboardFileToDownloads(
                      sourcePath: candidate.path,
                      preferredFileName: item,
                    );
                    savedCount++;
                  }
                }
              }
              if (savedCount > 0) {
                unawaited(PeerBoltPlatformChannel.showNotification(
                  title: 'Saved to Downloads',
                  body: '$savedCount item${savedCount == 1 ? '' : 's'} saved',
                  id: 56900 + (ev.session % 50),
                ));
              } else {
                unawaited(PeerBoltPlatformChannel.openFolder(srcDir));
              }
            }
          } catch (_) {
            unawaited(PeerBoltPlatformChannel.showNotification(
              title: 'Could not save clipboard item',
              body: 'The staged clipboard item may have expired.',
              id: 56950 + (ev.session % 50),
            ));
          }
        }
        break;
      default:
        break;
    }
  }

  void _armEveryoneRevertTimer() {
    _visibilityRevertTimer?.cancel();
    _visibilityRevertTimer = Timer.periodic(const Duration(seconds: 1), (timer) {
      if (_activeVisibility != FfiVisibilityMode.everyone ||
          _everyoneExpiresAtMs == null) {
        timer.cancel();
        _visibilityRevertTimer = null;
        return;
      }
      final remaining = VisibilityPolicy.remainingSeconds(_everyoneExpiresAtMs!);
      if (remaining <= 0) {
        timer.cancel();
        _visibilityRevertTimer = null;
        if (_initialized) {
          setVisibility(FfiVisibilityMode.contacts);
        } else {
          _activeVisibility = FfiVisibilityMode.contacts;
          _everyoneExpiresAtMs = null;
          _visibilitySecondsRemaining = 0;
          _visibilityController.add(FfiVisibilityMode.contacts);
          _visibilityCountdownController.add(0);
        }
        return;
      }
      if (remaining != _visibilitySecondsRemaining) {
        _visibilitySecondsRemaining = remaining;
        _visibilityCountdownController.add(remaining);
      }
    });
  }

  void setVisibility(FfiVisibilityMode mode, {int durationSecs = 0}) {
    _visibilityRevertTimer?.cancel();
    _visibilityRevertTimer = null;
    _activeVisibility = mode;
    if (mode == FfiVisibilityMode.everyone) {
      final effectiveSecs = durationSecs > 0
          ? durationSecs
          : VisibilityPolicy.defaultEveryoneDurationSecs;
      _everyoneExpiresAtMs =
          DateTime.now().toUtc().millisecondsSinceEpoch + effectiveSecs * 1000;
      _visibilitySecondsRemaining = effectiveSecs;
      _armEveryoneRevertTimer();
    } else {
      _everyoneExpiresAtMs = null;
      _visibilitySecondsRemaining = 0;
    }
    _visibilityController.add(mode);
    _visibilityCountdownController.add(_visibilitySecondsRemaining);
    if (_initialized) {
      // EngineController owns the 10-minute auto-revert to Trusted Only (§4.3 / §10.2)
      // so Rust's timer does not race into Hidden.
      _bindings.setVisibility(mode, durationSecs: 0);
    }
    if (Platform.isAndroid && _activeTransferSessions.isEmpty) {
      if (mode == FfiVisibilityMode.hidden) {
        unawaited(PeerBoltPlatformChannel.stopForegroundTransferService());
      } else {
        unawaited(PeerBoltPlatformChannel.startStandbyDiscoveryService());
      }
    }
    _syncDesktopTray();
    unawaited(_writePersistedSettings());
  }

  List<FfiInterfaceInfo> scanInterfaces() {
    final res = _bindings.scanInterfaces();
    _cachedInterfaces = res;
    return res;
  }

  static String _computeIfaceSig(List<FfiInterfaceInfo> ifaces) {
    final ips = <String>[];
    for (final iface in ifaces) {
      for (final ip in iface.ipv4Cidrs) {
        if (ip.isNotEmpty) ips.add(ip);
      }
    }
    ips.sort();
    return ips.join(',');
  }

  Future<void> _refreshInterfaceCacheOffUiThread({required bool initialSeed}) async {
    if (!_initialized || _ifaceScanInFlight) return;
    _ifaceScanInFlight = true;
    try {
      final ifaces = await Isolate.run(() => PbFfiBindings().scanInterfaces());
      if (!_initialized) return;
      _cachedInterfaces = ifaces;
      final sig = _computeIfaceSig(ifaces);
      if (initialSeed) {
        _lastWatchedIfaceSig = sig;
        return;
      }
      final epoch = DateTime.now().millisecondsSinceEpoch ~/ 600000;
      final ifaceChanged = sig != _lastWatchedIfaceSig;
      if (ifaceChanged || epoch != _lastDiscoveryEpoch) {
        _lastWatchedIfaceSig = sig;
        _lastDiscoveryEpoch = epoch;
        _emptyPeerTicks = 0;
        if (ifaceChanged) {
          _ifaceReconcileTimer?.cancel();
          _ifaceReconcileTimer = null;
          if (sig.isEmpty) {
            _pendingReconfirmPeerIds.clear();
            final staleIds = _peersById.keys.toList();
            _peersById.clear();
            _peersByAddr.clear();
            _peersByName.clear();
            for (final id in staleIds) {
              if (!_engineEventsController.isClosed) {
                _engineEventsController.add(PeerLostEvent(id));
              }
            }
            _syncDesktopTray();
            _syncAndroidTrustedPeers();
          } else if (_peersById.isNotEmpty) {
            // Keep visible peers on screen while discovery rebinds across the new/updated
            // adapter (e.g. direct Ethernet or Thunderbolt APIPA settling), then evict only
            // peers that fail to re-announce within 6 seconds.
            _pendingReconfirmPeerIds
              ..clear()
              ..addAll(_peersById.keys);
            final expectedEpoch = _engineEpoch;
            _ifaceReconcileTimer = Timer(const Duration(seconds: 6), () {
              if (!_initialized || _engineEpoch != expectedEpoch) return;
              final unconfirmed = _pendingReconfirmPeerIds.toList();
              _pendingReconfirmPeerIds.clear();
              var removedTrusted = false;
              var removedAny = false;
              for (final id in unconfirmed) {
                final removed = _peersById.remove(id);
                if (removed != null) {
                  removedAny = true;
                  if (removed.isTrusted) removedTrusted = true;
                  _peersByAddr.removeWhere((_, p) => p.peerIdHex == id);
                  _peersByName.removeWhere((_, p) => p.peerIdHex == id);
                  if (!_engineEventsController.isClosed) {
                    _engineEventsController.add(PeerLostEvent(id));
                  }
                }
              }
              if (removedTrusted) {
                _syncDesktopTray();
              }
              if (removedAny) {
                _syncAndroidTrustedPeers();
              }
            });
          }
        }
        if (sig.isNotEmpty) {
          try {
            startDiscovery();
          } catch (_) {}
        }
        return;
      }
      if (_activeVisibility != FfiVisibilityMode.hidden && _peersById.isEmpty) {
        _emptyPeerTicks++;
        if (_emptyPeerTicks >= 6) {
          _emptyPeerTicks = 0;
          restartDiscovery();
        }
      } else {
        _emptyPeerTicks = 0;
      }
    } catch (_) {
      // Ignore transient isolate/FFI scan errors
    } finally {
      _ifaceScanInFlight = false;
    }
  }

  /// Lightweight TCP + Hello reachability probe executed off the UI isolate.
  Future<FfiPeerProbeResult> probePeer({
    required List<String> targetAddrs,
    int timeoutMs = 3500,
  }) async {
    final addrs = List<String>.from(targetAddrs);
    final res = await Isolate.run(() => PbFfiBindings().probePeer(
          targetAddrs: addrs,
          timeoutMs: timeoutMs,
        ));
    if (res.peerIdHex.isNotEmpty && res.resolvedAddr.isNotEmpty) {
      cachePeerAddresses(res.peerIdHex, [res.resolvedAddr]);
    }
    return res;
  }

  /// Runs an authenticated, memory-only link speed test against [targetAddrs] (#41c / B10).
  Future<FfiLinkSpeedTestResult> testLinkSpeed({
    required List<String> targetAddrs,
    int durationMs = 3000,
  }) async {
    return Isolate.run(() => PbFfiBindings().testLinkSpeed(
          targetAddrs: targetAddrs,
          durationMs: durationMs,
        ));
  }

  /// Starts a zero-file mutual SAS pairing session that promotes both peers to Trusted.
  Future<int> pairPeer({
    required List<String> targetAddrs,
    String? qrUri,
  }) async {
    final addrs = List<String>.from(targetAddrs);
    final session = await Isolate.run(() => PbFfiBindings().pairPeer(
          targetAddrs: addrs,
          qrUri: qrUri,
        ));
    _pairingSessions.add(session);
    return session;
  }

  void _recordOutgoingSessionMetadata({
    required int session,
    required List<String> targetAddrs,
    required List<String> displayNames,
    String? qrUri,
    String? peerName,
  }) {
    FfiPeerInfo? matchedPeer;
    for (final addr in targetAddrs) {
      matchedPeer = _peersByAddr[addr] ?? _peersByAddr[addr.split(':').first];
      if (matchedPeer != null) break;
    }

    // Do NOT start _sessionStartTimes here — timer starts strictly on FfiSessionState.streaming.
    if (targetAddrs.isNotEmpty) {
      _sessionTargetAddrs[session] = List<String>.from(targetAddrs);
    }
    _sessionPeerNames[session] = (peerName != null && peerName.trim().isNotEmpty)
        ? peerName.trim()
        : (matchedPeer != null && matchedPeer.displayName.trim().isNotEmpty
            ? matchedPeer.displayName.trim()
            : (targetAddrs.isNotEmpty ? targetAddrs.first.split(':').first : 'Peer device'));
    _sessionTransferMethod[session] = (qrUri != null && qrUri.trim().isNotEmpty)
        ? 'QR Code'
        : (matchedPeer != null ? 'Nearby Discovery' : 'Manual IP');
    if (matchedPeer != null) {
      _sessionDiscoveredMedium[session] = matchedPeer.linkClass.displayName;
      _sessionPeerDeviceClass[session] = matchedPeer.deviceClass;
      if (matchedPeer.deviceOs != null && matchedPeer.deviceOs!.isNotEmpty) {
        _sessionPeerDeviceOs[session] = matchedPeer.deviceOs!;
      }
      if (matchedPeer.peerIdHex.length >= 8) {
        _sessionPeerIdShort[session] = matchedPeer.peerIdHex.substring(0, 8);
      }
    }
    _sessionFileNames[session] = displayNames;
    _sessionFilesTotal[session] = displayNames.length;
  }

  int sendFiles({
    required List<String> targetAddrs,
    List<String> paths = const [],
    List<FfiFdSourceItem> fdItems = const [],
    String? qrUri,
    String? peerName,
    bool isClipboard = false,
  }) {
    final session = _bindings.sendToPeer(
      targetAddrs: targetAddrs,
      sourcePaths: paths,
      fdItems: fdItems,
      qrUri: qrUri,
      isClipboard: isClipboard,
    );
    final names = <String>[
      ...paths.map((p) => p.split(Platform.pathSeparator).last),
      ...fdItems.map((f) => f.name),
    ];
    _recordOutgoingSessionMetadata(
      session: session,
      targetAddrs: targetAddrs,
      displayNames: names,
      qrUri: qrUri,
      peerName: peerName,
    );
    return session;
  }

  /// Sends an in-memory UTF-8 or binary payload (e.g., Quick Text or clipboard screenshot)
  /// directly from RAM without writing any temporary file to disk on the sender.
  int sendMemoryBlob({
    required List<String> targetAddrs,
    required String name,
    required Uint8List bytes,
    int? mtimeNs,
    String? qrUri,
    String? peerName,
    bool isClipboard = false,
  }) {
    final effectiveMtime = mtimeNs ?? (DateTime.now().microsecondsSinceEpoch * 1000);
    final session = _bindings.sendMemoryBlob(
      targetAddrs: targetAddrs,
      name: name,
      bytes: bytes,
      mtimeNs: effectiveMtime,
      qrUri: qrUri,
      isClipboard: isClipboard,
    );
    _recordOutgoingSessionMetadata(
      session: session,
      targetAddrs: targetAddrs,
      displayNames: [name],
      qrUri: qrUri,
      peerName: peerName,
    );
    return session;
  }


  /// Re-evaluates Android public Downloads access (e.g., after returning from
  /// the system "All files access" Settings screen) and migrates any stale
  /// app-private fallback path to `/storage/emulated/0/Download/PeerBolt`.
  Future<bool> refreshAndroidStorageDirectoryIfNeeded() async {
    if (!Platform.isAndroid || !_initialized || _refreshingAndroidStorage) {
      return false;
    }
    _refreshingAndroidStorage = true;
    try {
      final hasPerm = await PeerBoltPlatformChannel.hasStoragePermission();
      if (!hasPerm) return false;
      final publicRaw = await PeerBoltPlatformChannel.getPublicDownloadsDir();
      if (publicRaw == null || publicRaw.trim().isEmpty) return false;
      final publicDir = normalizeDirPath(publicRaw);
      await Directory(publicDir).create(recursive: true);

      var changed = false;
      var activeChanged = false;
      if (_defaultDownloadDir != publicDir) {
        _defaultDownloadDir = publicDir;
        changed = true;
      }
      if (isAndroidAppPrivatePath(_activeDownloadDir)) {
        if (_activeDownloadDir != publicDir) {
          _activeDownloadDir = publicDir;
          changed = true;
          activeChanged = true;
        }
      }
      if (!changed) return false;

      await _writePersistedSettings();
      if (activeChanged && _initialized && _activeTransferSessions.isEmpty) {
        try {
          _initialized = false;
          _bootEngineWithCurrentConfig();
        } catch (e) {
          debugPrint('Engine hot-restart after Android storage migration failed: $e');
          _initialized = true;
        }
      }
      return true;
    } catch (e) {
      debugPrint('refreshAndroidStorageDirectoryIfNeeded error: $e');
      return false;
    } finally {
      _refreshingAndroidStorage = false;
    }
  }

  /// Refreshes the OS default receive folder without re-triggering permission
  /// prompts, used when the user explicitly resets to the default folder.
  Future<String> refreshDefaultDownloadDir() async {
    _defaultDownloadDir = await _resolveDefaultDownloadDir(promptIfMissing: false);
    return _defaultDownloadDir;
  }

  /// Ensures receive folder exists and storage permission is granted on Android.
  /// Respects a custom receive folder configured in Settings.
  Future<(bool, String?)> prepareReceiveDir(int session) async {
    _receiveSessions.add(session);
    if (!Platform.isAndroid) {
      final dir = _activeDownloadDir.isNotEmpty ? _activeDownloadDir : null;
      if (dir != null) {
        await Directory(dir).create(recursive: true);
      }
      return (true, dir);
    }
    if (isAndroidScopedStorageUri(_activeDownloadDir)) {
      return (true, _activeDownloadDir);
    }
    final scopedDefault = await PeerBoltPlatformChannel.getDefaultScopedDownloadUri();
    if (scopedDefault != null && scopedDefault.isNotEmpty) {
      _defaultDownloadDir = scopedDefault;
      if (!isAndroidScopedStorageUri(_activeDownloadDir)) {
        _activeDownloadDir = scopedDefault;
      }
      return (true, _activeDownloadDir);
    }
    if (await PeerBoltPlatformChannel.hasStoragePermission()) {
      final publicRaw = await PeerBoltPlatformChannel.getPublicDownloadsDir();
      final publicDir =
          (publicRaw != null && publicRaw.trim().isNotEmpty)
              ? normalizeDirPath(publicRaw)
              : null;
      final isPrivateAndroidDir = isAndroidAppPrivatePath(_activeDownloadDir);
      String? targetDir = (_activeDownloadDir.isNotEmpty && !isPrivateAndroidDir)
          ? normalizeDirPath(_activeDownloadDir)
          : publicDir;
      if (targetDir != null && targetDir.isNotEmpty) {
        try {
          await Directory(targetDir).create(recursive: true);
          var settingsChanged = false;
          if (publicDir != null && _defaultDownloadDir != publicDir) {
            _defaultDownloadDir = publicDir;
            settingsChanged = true;
          }
          if (isPrivateAndroidDir || _activeDownloadDir.isEmpty) {
            _activeDownloadDir = targetDir;
            settingsChanged = true;
          }
          if (settingsChanged) {
            await _writePersistedSettings();
          }
          return (true, targetDir);
        } catch (_) {}
      }
      return (true, null);
    }
    // Storage access is offered up-front in the #42b onboarding wizard and Settings;
    // when declined/skipped, proceed seamlessly into the app-private fallback folder
    // instead of hijacking an active incoming accept with an OS settings screen.
    return (true, _activeDownloadDir.isNotEmpty ? _activeDownloadDir : null);
  }

  void acceptOffer({
    required int session,
    String? destDir,
    FfiCollisionPolicy policy = FfiCollisionPolicy.autoRename,
  }) {
    _receiveSessions.add(session);
    _sessionCollisionPolicy[session] = policy.name;
    final names = _sessionFileNames[session] ?? const <String>[];
    final isEphemeralClipboard = _sessionIsClipboard[session] == true &&
        names.length == 1 &&
        (QuickTextHelper.isQuickTextFilename(names.first) ||
            names.first.toLowerCase().endsWith('.txt') ||
            QuickTextHelper.isClipboardImageFilename(names.first));
    // Ephemeral clipboard text (.pbnote.txt) and single images MUST stage in
    // internal clipboard_pending_dir even when manual-accept callers pass PeerBolt/.
    String? effectiveDest;
    if (isEphemeralClipboard) {
      try {
        effectiveDest = _bindings.clipboardPendingDir();
      } catch (_) {}
    } else if (destDir != null && destDir.isNotEmpty) {
      effectiveDest = destDir;
    } else if (_activeDownloadDir.isNotEmpty) {
      effectiveDest = _activeDownloadDir;
    }
    if (effectiveDest != null && effectiveDest.isNotEmpty) {
      _sessionDestDirs[session] = effectiveDest;
    }
    _bindings.acceptOffer(
      session: session,
      destDir: isEphemeralClipboard ? null : effectiveDest,
      collisionPolicy: policy,
    );
  }

  void declineOffer(int session, {bool blockPeer = false}) {
    _declinedSessions.add(session);
    _bindings.declineOffer(session, blockPeer: blockPeer);
  }

  void confirmSas(int session, bool matches) =>
      _bindings.confirmSas(session, matches);

  void cancelSession(int session, {bool deletePartial = false}) {
    _userCancelledSessions[session] = deletePartial;
    _userCancelledForHistory[session] = deletePartial;
    try {
      _bindings.cancelSession(session, deletePartial: deletePartial);
    } catch (e) {
      if (e.toString().contains('SESSION_NOT_FOUND')) {
        _terminalSessions.add(session);
        _liveSessions.remove(session);
        _activeTransferSessions.remove(session);
        _syncTransferKeepAlive();
        if (!_engineEventsController.isClosed) {
          _engineEventsController.add(
            SessionStateEvent(
              session: session,
              state: FfiSessionState.cancelled,
              detail: 'Session already ended',
            ),
          );
        }
        return;
      }
      rethrow;
    }
  }

  String generateQrUri({
    required String ssid,
    required String psk,
    required String sec,
    required String ip,
    required int ttlSecs,
  }) {
    return _bindings.generateQrUri(
      ssid: ssid,
      psk: psk,
      sec: sec,
      ip: ip,
      ttlSecs: ttlSecs,
    );
  }

  FfiQrInfo parseQrUri(String uri) => _bindings.parseQrUri(uri);

  List<FfiTrustedPeer> listTrustedPeers() => _bindings.listTrustedPeers();
  void setPeerTrust(String peerId, FfiTrustLevel level) =>
      _bindings.setPeerTrust(peerId, level);
  void setPeerPolicy({
    required String peerId,
    required bool autoAcceptFiles,
    required bool autoAcceptClipboard,
    required bool autoCopyClipboard,
    int? maxSessionBytes,
  }) =>
      _bindings.setPeerPolicy(
        peerId: peerId,
        autoAcceptFiles: autoAcceptFiles,
        autoAcceptClipboard: autoAcceptClipboard,
        autoCopyClipboard: autoCopyClipboard,
        maxSessionBytes: maxSessionBytes,
      );
  String clipboardPendingDir() => _bindings.clipboardPendingDir();
  int sweepClipboardPending({int maxAgeSecs = 900}) =>
      _bindings.sweepClipboardPending(maxAgeSecs: maxAgeSecs);
  bool forgetPeer(String peerId) => _bindings.forgetPeer(peerId);

  List<FfiPartialTransfer> listPartialTransfers(String destDir) =>
      _bindings.listPartialTransfers(destDir);
  void deletePartialTransfer(String destDir, String partFileName) =>
      _bindings.deletePartialTransfer(destDir, partFileName);

  LoopbackBindResult loopbackBridgeBind() => _bindings.loopbackBridgeBind();
  dynamic getDiagnostics() => _bindings.getDiagnostics();

  /// Builds the full sanitized diagnostics bundle (#38).
  Future<Map<String, dynamic>> buildSanitizedDiagnosticsReport({
    required String firewallStatus,
  }) async {
    dynamic diagData;
    try {
      diagData = getDiagnostics();
    } catch (e) {
      diagData = {'error': e.toString()};
    }
    List<FfiInterfaceInfo> ifaces = const <FfiInterfaceInfo>[];
    try {
      ifaces = scanInterfaces();
    } catch (_) {}
    final cryptoBackend = parseCryptoBackendSummary(diagData);
    final logPath = rollingLogPath;
    final logExists = logPath.isNotEmpty && File(logPath).existsSync();
    return DiagnosticsExporter.buildReport(
      appVersion: BrandConfig.appVersion,
      osName: Platform.operatingSystem,
      osVersion: localOsVersion,
      telemetryCompiledOut: isTelemetryCompiledOut,
      anonymousStatsEnabled: _anonymousStatsEnabled,
      hardwareKeyWrapActive: hardwareKeyWrapActive,
      hasWrappedIdentityKeyFile: hasWrappedIdentityKeyFile,
      hasPlaintextIdentityKeyFile: hasPlaintextIdentityKeyFile,
      defaultCollisionPolicy: _defaultCollisionPolicy.toJson(),
      cryptoBackend: cryptoBackend,
      localPort: localPort,
      visibility: _activeVisibility.toJson(),
      linkPreference: _linkPreference,
      interfaces: ifaces,
      firewallStatus: firewallStatus,
      unredactedLogging: _unredactedLogging,
      logFileExists: logExists,
      logSizeBytes: rollingLogTotalBytes,
      engineDiagnostics: diagData,
      history: _history,
    );
  }
}

// ==========================================
// Riverpod Providers (§9.1, §9.2)
// ==========================================

/// Engine singleton service provider.
final engineServiceProvider = Provider<PeerBoltEngineService>((ref) {
  final service = PeerBoltEngineService();
  ref.onDispose(() => service.dispose());
  return service;
});

/// Holds the latest 10 Hz progress tick and clears synchronously on engine restart.
class ProgressTickNotifier extends StateNotifier<FfiProgressTick?> {
  StreamSubscription<FfiProgressTick>? _tickSub;
  StreamSubscription<FfiEngineEvent>? _eventSub;
  StreamSubscription<int>? _restartSub;

  ProgressTickNotifier(PeerBoltEngineService engine) : super(null) {
    _restartSub = engine.engineRestartStream.listen((_) {
      state = null;
    });
    _tickSub = engine.progressStream.listen((tick) {
      state = tick;
    });
    _eventSub = engine.eventsStream.listen((event) {
      final cur = state;
      if (cur == null) return;
      if (event is PeerPairedEvent && cur.session == event.session) {
        state = null;
      } else if (event is SessionStateEvent &&
          cur.session == event.session &&
          (event.state == FfiSessionState.completed ||
              event.state == FfiSessionState.cancelled ||
              event.state == FfiSessionState.failed)) {
        if (cur.bytesTotal == 0 && event.state != FfiSessionState.completed) {
          state = null;
        }
      }
    });
  }

  @override
  void dispose() {
    _tickSub?.cancel();
    _eventSub?.cancel();
    _restartSub?.cancel();
    super.dispose();
  }
}

/// Decoupled 10 Hz progress tick provider (null whenever engine restarts).
final progressTickProvider =
    StateNotifierProvider<ProgressTickNotifier, FfiProgressTick?>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return ProgressTickNotifier(engine);
});

/// Discrete low-frequency events stream provider.
final engineEventsProvider = StreamProvider.autoDispose<FfiEngineEvent>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return engine.eventsStream;
});

/// Discovered LAN peers provider.
final peersProvider = StateNotifierProvider<PeersNotifier, List<FfiPeerInfo>>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return PeersNotifier(engine);
});

class PeersNotifier extends StateNotifier<List<FfiPeerInfo>> {
  StreamSubscription<FfiEngineEvent>? _sub;
  StreamSubscription<int>? _restartSub;
  final Duration _lostDebounce;
  final Map<String, Timer> _pendingRemovals = <String, Timer>{};

  PeersNotifier(PeerBoltEngineService engine)
      : this.fromStreams(
          engine.eventsStream,
          restarts: engine.engineRestartStream,
          lostDebounce: const Duration(milliseconds: 450),
        );

  PeersNotifier.fromStreams(
    Stream<FfiEngineEvent> events, {
    Stream<int>? restarts,
    Duration lostDebounce = Duration.zero,
  })  : _lostDebounce = lostDebounce,
        super([]) {
    _sub = events.listen((event) {
      if (event is PeerFoundEvent) {
        _cancelPendingFor(event.peer);
        _upsertPeer(event.peer);
      } else if (event is PeerUpdatedEvent) {
        _cancelPendingFor(event.peer);
        _upsertPeer(event.peer);
      } else if (event is PeerLostEvent) {
        _scheduleRemoval(event.peerIdHex);
      }
    });
    _restartSub = restarts?.listen((_) {
      _cancelAllPending();
      state = [];
    });
  }

  void _cancelPendingFor(FfiPeerInfo peer) {
    _pendingRemovals.remove(peer.peerIdHex)?.cancel();
    final incomingHosts = _nonLoopbackHosts(peer.addresses);
    if (incomingHosts.isEmpty) return;
    for (final existing in state) {
      if (_nonLoopbackHosts(existing.addresses).any(incomingHosts.contains)) {
        _pendingRemovals.remove(existing.peerIdHex)?.cancel();
      }
    }
  }

  void _cancelAllPending() {
    for (final t in _pendingRemovals.values) {
      t.cancel();
    }
    _pendingRemovals.clear();
  }

  void _scheduleRemoval(String peerIdHex) {
    if (_lostDebounce == Duration.zero) {
      state = state.where((p) => p.peerIdHex != peerIdHex).toList();
      return;
    }
    _pendingRemovals[peerIdHex]?.cancel();
    _pendingRemovals[peerIdHex] = Timer(_lostDebounce, () {
      _pendingRemovals.remove(peerIdHex);
      if (!mounted) return;
      state = state.where((p) => p.peerIdHex != peerIdHex).toList();
    });
  }

  static String _extractHost(String addr) {
    final trimmed = addr.trim();
    if (trimmed.startsWith('[')) {
      final end = trimmed.indexOf(']');
      if (end > 1) return trimmed.substring(1, end).toLowerCase();
    }
    final colon = trimmed.lastIndexOf(':');
    if (colon > 0 && trimmed.indexOf(':') == colon) {
      return trimmed.substring(0, colon).toLowerCase();
    }
    return trimmed.toLowerCase();
  }

  static bool _isLoopbackHost(String host) =>
      host == '127.0.0.1' || host == '::1' || host == 'localhost';

  static Set<String> _nonLoopbackHosts(List<String> addrs) {
    final out = <String>{};
    for (final addr in addrs) {
      final h = _extractHost(addr);
      if (h.isNotEmpty && !_isLoopbackHost(h)) {
        out.add(h);
      }
    }
    return out;
  }

  void _upsertPeer(FfiPeerInfo incoming) {
    final incomingAddrs = incoming.addresses.toSet();
    final incomingHosts = _nonLoopbackHosts(incoming.addresses);
    var merged = incoming;
    final next = <FfiPeerInfo>[];
    int? insertIndex;

    for (final existing in state) {
      final sameId =
          existing.peerIdHex.isNotEmpty && existing.peerIdHex == incoming.peerIdHex;
      final sameAddr =
          incomingAddrs.isNotEmpty && existing.addresses.any(incomingAddrs.contains);
      final existingHosts = _nonLoopbackHosts(existing.addresses);
      final sameNonLoopbackHost =
          incomingHosts.isNotEmpty && existingHosts.any(incomingHosts.contains);

      if (sameId || sameAddr || sameNonLoopbackHost) {
        insertIndex ??= next.length;

        final incomingUnknown =
            incoming.displayName.trim().isEmpty || incoming.displayName == 'Unknown Peer';
        final existingNamed =
            existing.displayName.trim().isNotEmpty && existing.displayName != 'Unknown Peer';

        // Keep multi-interface addresses for the same token, but purge dead old-port
        // entries whenever a peer restarts with a new token or shifts ports on the same host.
        final List<String> mergedAddrs;
        if (sameId) {
          final mergedSet = <String>{...incoming.addresses};
          for (final oldAddr in existing.addresses) {
            final oldHost = _extractHost(oldAddr);
            if (!incomingHosts.contains(oldHost) || incomingAddrs.contains(oldAddr)) {
              mergedSet.add(oldAddr);
            }
          }
          mergedAddrs = mergedSet.toList();
        } else {
          mergedAddrs = incoming.addresses.isNotEmpty
              ? List<String>.from(incoming.addresses)
              : List<String>.from(existing.addresses);
        }

        merged = FfiPeerInfo(
          peerIdHex: incoming.peerIdHex.isNotEmpty ? incoming.peerIdHex : existing.peerIdHex,
          displayName: (incomingUnknown && existingNamed)
              ? existing.displayName
              : incoming.displayName,
          deviceClass: (incomingUnknown && existingNamed)
              ? existing.deviceClass
              : incoming.deviceClass,
          deviceOs: incoming.deviceOs ?? existing.deviceOs,
          addresses: mergedAddrs,
          linkClass: incoming.linkClass,
          lastSeenEpochMs: incoming.lastSeenEpochMs >= existing.lastSeenEpochMs
              ? incoming.lastSeenEpochMs
              : existing.lastSeenEpochMs,
          isTrusted: incoming.isTrusted,
          trustedPeerIdHex: incoming.isTrusted
              ? (incoming.trustedPeerIdHex ?? existing.trustedPeerIdHex)
              : null,
        );
      } else {
        next.add(existing);
      }
    }

    if (insertIndex != null) {
      next.insert(insertIndex, merged);
    } else {
      next.add(merged);
    }
    state = next;
  }

  @override
  void dispose() {
    _cancelAllPending();
    _sub?.cancel();
    _restartSub?.cancel();
    super.dispose();
  }
}

/// Terminal outcome for a session reported by SessionCompleted / SessionState events.
class SessionOutcome {
  final int session;
  final FfiSessionState state;
  final int bytesTransferred;
  final int filesTransferred;
  final int skippedSymlinks;
  final int durationMs;
  final double avgSpeedMBps;
  final double peakSpeedMBps;

  const SessionOutcome({
    required this.session,
    required this.state,
    this.bytesTransferred = 0,
    this.filesTransferred = 0,
    this.skippedSymlinks = 0,
    this.durationMs = 0,
    this.avgSpeedMBps = 0.0,
    this.peakSpeedMBps = 0.0,
  });
}

final sessionOutcomesProvider =
    StateNotifierProvider<SessionOutcomesNotifier, Map<int, SessionOutcome>>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return SessionOutcomesNotifier(engine);
});

class SessionOutcomesNotifier extends StateNotifier<Map<int, SessionOutcome>> {
  final PeerBoltEngineService _engine;
  StreamSubscription<FfiEngineEvent>? _sub;
  StreamSubscription<int>? _restartSub;

  static Map<int, SessionOutcome> _seedOutcomes(PeerBoltEngineService engine) {
    final seeded = <int, SessionOutcome>{};
    for (final entry in engine.completedRecordsBySession.entries) {
      final rec = entry.value;
      final FfiSessionState st;
      if (rec.status == TransferStatus.completed) {
        st = FfiSessionState.completed;
      } else if (rec.status == TransferStatus.failed) {
        st = FfiSessionState.failed;
      } else {
        st = FfiSessionState.cancelled;
      }
      seeded[entry.key] = SessionOutcome(
        session: entry.key,
        state: st,
        bytesTransferred: rec.bytesTransferred,
        filesTransferred: rec.fileCount,
        skippedSymlinks: rec.skippedSymlinks,
        durationMs: rec.durationMs,
        avgSpeedMBps: rec.avgSpeedMBps,
        peakSpeedMBps: rec.peakSpeedMBps,
      );
    }
    return seeded;
  }

  SessionOutcomesNotifier(this._engine) : super(_seedOutcomes(_engine)) {
    _restartSub = _engine.engineRestartStream.listen((_) {
      state = const {};
    });
    _sub = _engine.eventsStream.listen((event) {
      if (event is SessionCompletedEvent) {
        final existing = state[event.session];
        if (existing?.state == FfiSessionState.cancelled) return;
        final rec = _engine.recordForSession(event.session);
        state = {
          ...state,
          event.session: SessionOutcome(
            session: event.session,
            state: event.success ? FfiSessionState.completed : FfiSessionState.failed,
            bytesTransferred: event.bytesTransferred,
            filesTransferred: event.filesTransferred,
            skippedSymlinks: event.skippedSymlinks > 0
                ? event.skippedSymlinks
                : (rec?.skippedSymlinks ?? 0),
            durationMs: rec?.durationMs ?? event.durationMs,
            avgSpeedMBps: rec?.avgSpeedMBps ?? 0.0,
            peakSpeedMBps: rec?.peakSpeedMBps ?? 0.0,
          ),
        };
      } else if (event is PeerPairedEvent) {
        state = {
          ...state,
          event.session: SessionOutcome(
            session: event.session,
            state: FfiSessionState.completed,
            bytesTransferred: 0,
            filesTransferred: 0,
          ),
        };
      } else if (event is SessionStateEvent &&
          (event.state == FfiSessionState.completed ||
              event.state == FfiSessionState.cancelled ||
              event.state == FfiSessionState.failed)) {
        if (event.state == FfiSessionState.cancelled &&
            _engine.isDeclinedSession(event.session)) {
          return;
        }
        final existing = state[event.session];
        if (existing == null || existing.state != FfiSessionState.completed) {
          state = {
            ...state,
            event.session: SessionOutcome(
              session: event.session,
              state: event.state,
              bytesTransferred: existing?.bytesTransferred ?? 0,
              filesTransferred: existing?.filesTransferred ?? 0,
            ),
          };
        }
      }
    });
  }

  @override
  void dispose() {
    _sub?.cancel();
    _restartSub?.cancel();
    super.dispose();
  }
}

final dismissedSessionProvider = StateProvider<int?>((ref) => null);

/// Live pre-connection, stall, and reconnection state for the active session (#15).
class SessionConnectionStatus {
  final int session;
  final FfiSessionState state;
  final DateTime stateEnteredAt;
  final int reconnectAttempts;
  final String? detail;

  const SessionConnectionStatus({
    required this.session,
    required this.state,
    required this.stateEnteredAt,
    this.reconnectAttempts = 0,
    this.detail,
  });

  bool get isPreConnectionStallCandidate =>
      state == FfiSessionState.connecting ||
      state == FfiSessionState.waitingForAccept;

  bool get isReconnecting => state == FfiSessionState.reconnecting;
}

/// Returns an inline diagnostic hint when a session stalls in Connecting or WaitingForAccept
/// for at least `stallThreshold` (default 6 s), or while actively Reconnecting (#15).
String? buildStallDiagnosticHint(
  SessionConnectionStatus? status, {
  DateTime? now,
  Duration stallThreshold = const Duration(seconds: 6),
}) {
  if (status == null) return null;
  if (status.state == FfiSessionState.reconnecting) {
    final attemptText = status.reconnectAttempts > 0
        ? 'Attempt #${status.reconnectAttempts}'
        : 'Retrying';
    final detail = status.detail?.trim();
    if (detail != null && detail.isNotEmpty) {
      return '$attemptText — $detail';
    }
    return '$attemptText — Waiting for the network link to recover…';
  }
  if (!status.isPreConnectionStallCandidate) return null;

  final elapsed = (now ?? DateTime.now()).difference(status.stateEnteredAt);
  if (elapsed < stallThreshold) return null;

  if (status.state == FfiSessionState.connecting) {
    return 'Taking longer than usual to connect (${elapsed.inSeconds}s). '
        'Check if Wi-Fi AP client isolation is enabled, a firewall is blocking ports 41330–41349, '
        'or the other device left the network.';
  }
  return 'Still waiting for the receiver to accept (${elapsed.inSeconds}s). '
      'Check if the receiver screen is locked or the incoming offer prompt is hidden.';
}

final sessionConnectionProvider =
    StateNotifierProvider<SessionConnectionNotifier, SessionConnectionStatus?>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return SessionConnectionNotifier(engine);
});

class SessionConnectionNotifier extends StateNotifier<SessionConnectionStatus?> {
  StreamSubscription<FfiEngineEvent>? _sub;
  StreamSubscription<int>? _restartSub;
  final DateTime Function() _clock;

  SessionConnectionNotifier(PeerBoltEngineService engine)
      : this.fromStreams(
          engine.eventsStream,
          restarts: engine.engineRestartStream,
        );

  SessionConnectionNotifier.fromStreams(
    Stream<FfiEngineEvent> events, {
    Stream<int>? restarts,
    DateTime Function()? clock,
  })  : _clock = clock ?? DateTime.now,
        super(null) {
    _sub = events.listen(_onEvent);
    _restartSub = restarts?.listen((_) {
      state = null;
    });
  }

  void _onEvent(FfiEngineEvent event) {
    if (event is SessionStateEvent) {
      final prev = state;
      final sameSession = prev != null && prev.session == event.session;
      final now = _clock();

      int attempts = sameSession ? prev.reconnectAttempts : 0;
      if (event.state == FfiSessionState.reconnecting) {
        attempts += 1;
      } else if (event.state == FfiSessionState.streaming ||
          event.state == FfiSessionState.completed ||
          event.state == FfiSessionState.cancelled ||
          event.state == FfiSessionState.failed) {
        attempts = 0;
      }

      final enteredAt = (sameSession && prev.state == event.state)
          ? prev.stateEnteredAt
          : now;

      state = SessionConnectionStatus(
        session: event.session,
        state: event.state,
        stateEnteredAt: enteredAt,
        reconnectAttempts: attempts,
        detail: event.detail,
      );
    } else if (event is PeerPairedEvent) {
      final prev = state;
      if (prev != null && prev.session == event.session) {
        state = null;
      }
    } else if (event is SessionCompletedEvent) {
      final prev = state;
      if (prev != null && prev.session == event.session) {
        state = SessionConnectionStatus(
          session: event.session,
          state: event.success ? FfiSessionState.completed : FfiSessionState.failed,
          stateEnteredAt: _clock(),
          reconnectAttempts: 0,
        );
      }
    }
  }

  @override
  void dispose() {
    _sub?.cancel();
    _restartSub?.cancel();
    super.dispose();
  }
}

/// Trusted peer records provider.
final trustedPeersProvider =
    StateNotifierProvider<TrustedPeersNotifier, List<FfiTrustedPeer>>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return TrustedPeersNotifier(engine);
});

class TrustedPeersNotifier extends StateNotifier<List<FfiTrustedPeer>> {
  final PeerBoltEngineService _engine;
  StreamSubscription<int>? _restartSub;
  StreamSubscription<FfiEngineEvent>? _eventSub;

  TrustedPeersNotifier(this._engine) : super([]) {
    refresh();
    _restartSub = _engine.engineRestartStream.listen((_) => refresh());
    _eventSub = _engine.eventsStream.listen((ev) {
      if (ev is PeerPairedEvent ||
          ev is SessionCompletedEvent ||
          (state.isEmpty && ev is PeerFoundEvent)) {
        refresh();
      }
    });
  }

  void refresh() {
    try {
      final list = _engine.listTrustedPeers();
      state = list;
      _engine.syncAndroidShortcutsNow();
    } catch (_) {
      // Preserve last known trusted list across transient errors or pre-init reads
    }
  }

  @override
  void dispose() {
    _restartSub?.cancel();
    _eventSub?.cancel();
    super.dispose();
  }

  void setTrust(String peerId, FfiTrustLevel level) {
    _engine.setPeerTrust(peerId, level);
    refresh();
  }

  void setPolicy({
    required String peerId,
    required bool autoAcceptFiles,
    required bool autoAcceptClipboard,
    required bool autoCopyClipboard,
    int? maxSessionBytes,
  }) {
    _engine.setPeerPolicy(
      peerId: peerId,
      autoAcceptFiles: autoAcceptFiles,
      autoAcceptClipboard: autoAcceptClipboard,
      autoCopyClipboard: autoCopyClipboard,
      maxSessionBytes: maxSessionBytes,
    );
    refresh();
  }

  void forget(String peerId) {
    _engine.forgetPeer(peerId);
    refresh();
  }
}

/// Read-only summary of incomplete `.part` files older than the reminder threshold.
/// Never deletes files automatically; used solely to prompt user review in Partials.
class StalePartialsSummary {
  final int count;
  final int totalBytes;

  const StalePartialsSummary({
    required this.count,
    required this.totalBytes,
  });
}

StalePartialsSummary summarizeStalePartials(
  List<FfiPartialTransfer> partials,
  String destDir, {
  Duration maxAge = const Duration(days: 7),
  DateTime? now,
}) {
  if (partials.isEmpty || destDir.isEmpty) {
    return const StalePartialsSummary(count: 0, totalBytes: 0);
  }
  final cutoff = (now ?? DateTime.now()).subtract(maxAge);
  int staleCount = 0;
  int staleBytes = 0;

  for (final item in partials) {
    if (item.partPath.isEmpty) continue;
    final candidate = File(item.partPath);
    final file = candidate.isAbsolute
        ? candidate
        : File('$destDir${Platform.pathSeparator}${item.partPath}');
    try {
      if (!file.existsSync()) continue;
      final stat = file.statSync();
      if (stat.modified.isBefore(cutoff)) {
        staleCount++;
        staleBytes += item.bytesTotal > 0 ? item.bytesTotal : stat.size;
      }
    } catch (_) {}
  }

  return StalePartialsSummary(count: staleCount, totalBytes: staleBytes);
}

/// Partial downloads provider.
final partialTransfersProvider =
    StateNotifierProvider<PartialTransfersNotifier, List<FfiPartialTransfer>>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return PartialTransfersNotifier(engine);
});

/// Session-scoped set of muted sender keys (`id:<peer_id>` or `name:<sender>`) (#36b).
final mutedOfferPeersProvider = StateProvider<Set<String>>((ref) => const <String>{});

class AppSettings {
  final String deviceName;
  final String downloadDir;
  final String defaultDownloadDir;
  final FfiCollisionPolicy collisionPolicy;
  final String linkPreference;
  final SpeedUnit speedUnit;
  final bool unredactedLogging;
  final bool dimScreenWhileTransferring;
  final bool minimizeToTray;
  final bool launchAtLogin;
  final int clipboardAutoClearSeconds;
  final bool anonymousStatsEnabled;
  final bool anonymousStatsPromptDismissed;
  final bool autoUpdateCheckEnabled;
  final bool onboardingCompleted;
  final String localeCode;
  final String themeMode;

  const AppSettings({
    required this.deviceName,
    required this.downloadDir,
    required this.defaultDownloadDir,
    this.collisionPolicy = FfiCollisionPolicy.autoRename,
    this.linkPreference = 'all',
    this.speedUnit = SpeedUnit.mbPerSec,
    this.unredactedLogging = false,
    this.dimScreenWhileTransferring = false,
    this.minimizeToTray = false,
    this.launchAtLogin = false,
    this.clipboardAutoClearSeconds = 0,
    this.anonymousStatsEnabled = false,
    this.anonymousStatsPromptDismissed = true,
    this.autoUpdateCheckEnabled = true,
    this.onboardingCompleted = true,
    this.localeCode = 'system',
    this.themeMode = 'system',
  });
}

final appSettingsProvider =
    StateNotifierProvider<AppSettingsNotifier, AppSettings>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return AppSettingsNotifier(engine);
});

class AppSettingsNotifier extends StateNotifier<AppSettings> {
  final PeerBoltEngineService _engine;

  AppSettingsNotifier(this._engine) : super(_engine.currentSettings);

  void syncFromEngine() {
    state = _engine.currentSettings;
  }

  Future<bool> update({
    String? deviceName,
    String? downloadDir,
    String? downloadDirBookmark,
    bool clearDownloadDirBookmark = false,
    FfiCollisionPolicy? collisionPolicy,
    String? linkPreference,
    SpeedUnit? speedUnit,
    bool? unredactedLogging,
    bool? dimScreenWhileTransferring,
    bool? minimizeToTray,
    bool? launchAtLogin,
    int? clipboardAutoClearSeconds,
    bool? anonymousStatsEnabled,
    bool? anonymousStatsPromptDismissed,
    bool? autoUpdateCheckEnabled,
    bool? onboardingCompleted,
    String? localeCode,
    String? themeMode,
  }) async {
    final appliedImmediately = await _engine.updateSettings(
      deviceName: deviceName,
      downloadDir: downloadDir,
      downloadDirBookmark: downloadDirBookmark,
      clearDownloadDirBookmark: clearDownloadDirBookmark,
      collisionPolicy: collisionPolicy,
      linkPreference: linkPreference,
      speedUnit: speedUnit,
      unredactedLogging: unredactedLogging,
      dimScreenWhileTransferring: dimScreenWhileTransferring,
      minimizeToTray: minimizeToTray,
      launchAtLogin: launchAtLogin,
      clipboardAutoClearSeconds: clipboardAutoClearSeconds,
      anonymousStatsEnabled: anonymousStatsEnabled,
      anonymousStatsPromptDismissed: anonymousStatsPromptDismissed,
      autoUpdateCheckEnabled: autoUpdateCheckEnabled,
      onboardingCompleted: onboardingCompleted,
      localeCode: localeCode,
      themeMode: themeMode,
    );
    state = _engine.currentSettings;
    return appliedImmediately;
  }

  Future<bool> resetDownloadDir() async {
    final def = await _engine.refreshDefaultDownloadDir();
    if (def.isEmpty) return true;
    return update(downloadDir: def, clearDownloadDirBookmark: true);
  }
}

class PartialTransfersNotifier extends StateNotifier<List<FfiPartialTransfer>> {
  final PeerBoltEngineService _engine;
  String _currentDir = '';

  PartialTransfersNotifier(this._engine) : super([]);

  String get currentDir =>
      _currentDir.isNotEmpty ? _currentDir : _engine.activeDownloadDir;

  int get totalAllocatedBytes =>
      state.fold<int>(0, (sum, item) => sum + item.bytesTotal);

  void loadActiveDir() {
    final target = _engine.activeDownloadDir;
    if (target.isNotEmpty) {
      loadForDir(target);
    }
  }

  void loadForDir(String destDir) {
    if (destDir.isEmpty) return;
    _currentDir = destDir;
    try {
      state = _engine.listPartialTransfers(destDir);
    } catch (_) {
      state = [];
    }
  }

  void deletePartial(String partFileName) {
    final dir = currentDir;
    if (dir.isNotEmpty) {
      _engine.deletePartialTransfer(dir, partFileName);
      loadForDir(dir);
    }
  }

  int deleteAllPartials() {
    final dir = currentDir;
    if (dir.isEmpty || state.isEmpty) return 0;
    int freed = 0;
    final items = List<FfiPartialTransfer>.from(state);
    for (final item in items) {
      try {
        _engine.deletePartialTransfer(dir, item.partPath);
        freed += item.bytesTotal;
      } catch (_) {}
    }
    loadForDir(dir);
    return freed;
  }
}

/// Diagnostics provider.
final diagnosticsProvider = FutureProvider.autoDispose<dynamic>((ref) async {
  final engine = ref.watch(engineServiceProvider);
  return engine.getDiagnostics();
});



/// Selected sub-tab inside ActivityHubScreen (0 = History, 1 = Received, 2 = Partials).
final activityTabIndexProvider = StateProvider<int>((ref) => 0);

/// Persisted transfer history provider.
final transferHistoryProvider =
    StateNotifierProvider<TransferHistoryNotifier, List<TransferRecord>>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return TransferHistoryNotifier(engine);
});

class TransferHistoryNotifier extends StateNotifier<List<TransferRecord>> {
  final PeerBoltEngineService _engine;
  StreamSubscription<List<TransferRecord>>? _sub;

  TransferHistoryNotifier(this._engine) : super(_engine.transferHistory) {
    _sub = _engine.historyStream.listen((items) {
      state = items;
    });
  }

  void syncFromEngine() {
    state = _engine.transferHistory;
  }

  Future<void> clearAll() => _engine.clearTransferHistory();

  Future<void> deleteById(String id) => _engine.deleteHistoryRecord(id);

  @override
  void dispose() {
    _sub?.cancel();
    super.dispose();
  }
}

/// Staged files/FDs/blobs/text/link delivered via Android Share Sheet (#30) or desktop drop (#31).
final pendingShareProvider = StateProvider<PendingSharePayload?>((ref) => null);

/// Replaces or clears [pendingShareProvider], deterministically releasing any previously
/// staged Android `content://` FDs that are no longer referenced.
void replacePendingShare(WidgetRef ref, PendingSharePayload? next) {
  final previous = ref.read(pendingShareProvider);
  ref.read(pendingShareProvider.notifier).state = next;
  if (previous != null && previous.hasFdRefs) {
    final keptTokens = next?.fdTokens.toSet() ?? const <String>{};
    final toRelease =
        previous.fdTokens.where((t) => !keptTokens.contains(t)).toList();
    if (toRelease.isNotEmpty) {
      unawaited(PeerBoltPlatformChannel.releaseStagedFds(toRelease));
    }
  }
}


final pendingOffersProvider =
    StateNotifierProvider<PendingOffersNotifier, List<IncomingOfferEvent>>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return PendingOffersNotifier(engine);
});

class PendingOffersNotifier extends StateNotifier<List<IncomingOfferEvent>> {
  StreamSubscription<FfiEngineEvent>? _sub;
  StreamSubscription<int>? _restartSub;

  PendingOffersNotifier(PeerBoltEngineService engine) : super(const []) {
    _sub = engine.eventsStream.listen(_onEvent);
    _restartSub = engine.engineRestartStream.listen((_) => state = const []);
  }

  void _onEvent(FfiEngineEvent event) {
    if (event is IncomingOfferEvent) {
      if (!state.any((o) => o.session == event.session)) {
        state = [...state, event];
      }
    } else if (event is SessionCompletedEvent || event is PeerPairedEvent) {
      final sess = event is SessionCompletedEvent
          ? event.session
          : (event as PeerPairedEvent).session;
      removeSession(sess);
    } else if (event is SessionStateEvent &&
        event.state != FfiSessionState.waitingForAccept &&
        event.state != FfiSessionState.connecting &&
        event.state != FfiSessionState.handshaking) {
      removeSession(event.session);
    }
  }

  void removeSession(int session) {
    if (state.any((o) => o.session == session)) {
      state = state.where((o) => o.session != session).toList();
    }
  }

  @override
  void dispose() {
    _sub?.cancel();
    _restartSub?.cancel();
    super.dispose();
  }
}


/// 1 Hz live speed & stream-count timeline stream for active transfers (#41c / B4).
final liveSpeedTimelineProvider =
    StreamProvider<({int session, List<SpeedTimelineSample> samples})?>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return engine.timelineStream;
});


/// 1 Hz live Wi-Fi radio telemetry stream (Android WifiInfo, #41d / C1).
final liveWifiTelemetryProvider = StreamProvider<WifiLinkTelemetry?>((ref) {
  final engine = ref.watch(engineServiceProvider);
  return engine.wifiTelemetryStream;
});


/// Tracks clipboard sessions already saved to `PeerBolt/` so duplicate saves are prevented.
final savedClipboardPathsProvider = StreamProvider<Map<int, String>>((ref) async* {
  final engine = ref.watch(engineServiceProvider);
  yield engine.savedClipboardPaths;
  yield* engine.savedClipboardStream;
});

/// Reactive map of received clipboard media events so TransferProgressCard updates
/// immediately after async post-processing completes.
final recentClipboardMediaProvider =
    StreamProvider<Map<int, ReceivedClipboardMediaEvent>>((ref) async* {
  final engine = ref.watch(engineServiceProvider);
  yield engine.recentClipboardMediaMap;
  yield* engine.recentClipboardMediaStream;
});

/// Reactive map of received quick-text events so TransferProgressCard updates
/// immediately after async post-processing completes.
final recentQuickTextsProvider =
    StreamProvider<Map<int, ReceivedQuickTextEvent>>((ref) async* {
  final engine = ref.watch(engineServiceProvider);
  yield engine.recentQuickTextsMap;
  yield* engine.recentQuickTextsStream;
});
