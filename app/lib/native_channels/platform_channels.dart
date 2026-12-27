// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'dart:io';
import 'package:flutter/services.dart';
import '../core/share_intent_model.dart';
import '../core/link_intelligence.dart';
import '../core/windows_firewall_helper.dart';

/// Dart wrapper over native platform method channel (`in.premansh.peerbolt/native`)
/// per §3.6, §8.1, §8.2, §8.3, and Phase 5 (#29, #30).
typedef NotificationActionMap = Map<String, String>;

typedef TrustedPeerSyncMap = Map<String, Object>;

class QuickClipboardSendEvent {
  final String peerId;
  final PendingSharePayload payload;
  final bool isClipboard;
  const QuickClipboardSendEvent({
    required this.peerId,
    required this.payload,
    this.isClipboard = true,
  });
}

class NotificationActionEvent {
  final String actionId;
  final int session;
  final int notificationId;
  final String? copyText;
  const NotificationActionEvent({
    required this.actionId,
    required this.session,
    required this.notificationId,
    this.copyText,
  });
}

/// Metadata returned by Android `WifiManager.startLocalOnlyHotspot()` (#41d / C7-Android).
class LocalOnlyHotspotInfo {
  final String ssid;
  final String passphrase;
  final String security;
  final String band;
  final String? ip;

  const LocalOnlyHotspotInfo({
    required this.ssid,
    required this.passphrase,
    required this.security,
    required this.band,
    this.ip,
  });

  factory LocalOnlyHotspotInfo.fromJson(Map<String, dynamic> json) {
    return LocalOnlyHotspotInfo(
      ssid: json['ssid'] as String? ?? '',
      passphrase: json['passphrase'] as String? ?? '',
      security: json['security'] as String? ?? 'wpa2',
      band: json['band'] as String? ?? '2.4 / 5 GHz',
      ip: json['ip'] as String?,
    );
  }
}

typedef ScopedFileMap = Map<String, dynamic>;

class PeerBoltPlatformChannel {
  static const MethodChannel _channel = MethodChannel('in.premansh.peerbolt/native');
  static bool _callbacksRegistered = false;

  static final StreamController<int> _notificationCancelController =
      StreamController<int>.broadcast();
  static final StreamController<({int session, bool deletePartial})>
      _notificationCancelActionController =
      StreamController<({int session, bool deletePartial})>.broadcast();
  static final StreamController<PendingSharePayload> _sharedContentController =
      StreamController<PendingSharePayload>.broadcast();
  static final StreamController<bool> _dragHoverController =
      StreamController<bool>.broadcast();
  static final StreamController<QuickClipboardSendEvent> _quickClipboardSendController =
      StreamController<QuickClipboardSendEvent>.broadcast();
  static Stream<QuickClipboardSendEvent> get quickClipboardSendStream =>
      _quickClipboardSendController.stream;

  static final StreamController<NotificationActionEvent> _notificationActionController =
      StreamController<NotificationActionEvent>.broadcast();
  static Stream<NotificationActionEvent> get notificationActionStream =>
      _notificationActionController.stream;

  static final StreamController<String> _traySendClipboardController =
      StreamController<String>.broadcast();

  /// Fires when the user taps Pause/Cancel on the Android transfer notification (#29).
  static Stream<int> get notificationCancelStream =>
      _notificationCancelController.stream;

  /// Fires with explicit `deletePartial` distinction for Android Pause vs Cancel notification actions.
  static Stream<({int session, bool deletePartial})> get notificationCancelActionStream =>
      _notificationCancelActionController.stream;

  /// Fires when Android delivers a Share Sheet / `peerbolt://` intent (#30) or desktop receives dropped files (#31).
  static Stream<PendingSharePayload> get sharedContentStream =>
      _sharedContentController.stream;

  /// Fires while files are dragged over the desktop app window (#31).
  static Stream<bool> get dragHoverStream => _dragHoverController.stream;

  /// Fires when the user selects a peer from the Linux tray "Send Clipboard" submenu.
  static Stream<String> get traySendClipboardStream =>
      _traySendClipboardController.stream;

  /// Registers the native-to-Dart method call handler idempotently.
  static void ensureNativeCallbacksRegistered() {
    if (_callbacksRegistered) return;
    _callbacksRegistered = true;
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'onNotificationCancel') {
        final args = call.arguments as Map<dynamic, dynamic>?;
        final session = (args?['session'] as num?)?.toInt() ?? 0;
        final deletePartial = (args?['deletePartial'] as bool?) ?? false;
        _notificationCancelController.add(session);
        _notificationCancelActionController.add((session: session, deletePartial: deletePartial));
      } else if (call.method == 'onSharedContent') {
        final payload = PendingSharePayload.fromChannelMap(
          call.arguments as Map<dynamic, dynamic>?,
        );
        if (payload != null) {
          _sharedContentController.add(payload);
        }
      } else if (call.method == 'onDragStateChanged') {
        final args = call.arguments as Map<dynamic, dynamic>?;
        final dragging = args?['dragging'] as bool? ?? false;
        _dragHoverController.add(dragging);
      } else if (call.method == 'onQuickClipboardSend') {
        final args = call.arguments as Map<dynamic, dynamic>?;
        final pid = args?['peerId'] as String?;
        final payload = PendingSharePayload.fromChannelMap(args);
        if (pid != null && pid.isNotEmpty && payload != null && !payload.isEmpty) {
          _quickClipboardSendController.add(QuickClipboardSendEvent(
            peerId: pid,
            payload: payload,
            isClipboard: (args?['isClipboard'] as bool?) ?? true,
          ));
        }
      } else if (call.method == 'onNotificationAction') {
        final args = call.arguments as Map<dynamic, dynamic>?;
        final aid = args?['actionId'] as String?;
        if (aid != null && aid.isNotEmpty) {
          _notificationActionController.add(NotificationActionEvent(
            actionId: aid,
            session: (args?['session'] as num?)?.toInt() ?? 0,
            notificationId: (args?['id'] as num?)?.toInt() ?? 0,
            copyText: args?['copyText'] as String?,
          ));
        }
      } else if (call.method == 'onTraySendClipboard') {
        final args = call.arguments as Map<dynamic, dynamic>?;
        final peerId = args?['peerId'] as String?;
        if (peerId != null && peerId.isNotEmpty) {
          _traySendClipboardController.add(peerId);
        }
      }
    });
  }

  /// Consumes any cold-start Android Share Sheet or `peerbolt://` deep-link payload (#30).
  static Future<PendingSharePayload?> consumeInitialShare() async {
    if (!Platform.isAndroid) return null;
    ensureNativeCallbacksRegistered();
    try {
      final raw = await _channel.invokeMapMethod<dynamic, dynamic>('consumeInitialShare');
      return PendingSharePayload.fromChannelMap(raw);
    } catch (_) {
      return null;
    }
  }

  /// Checks runtime notification permission on Android 13+, macOS, and iOS.
  static Future<bool> hasNotificationPermission() async {
    if (!Platform.isAndroid && !Platform.isMacOS && !Platform.isIOS) return true;
    try {
      final granted = await _channel.invokeMethod<bool>('hasNotificationPermission');
      return granted ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Requests runtime notification permission on Android 13+, macOS, and iOS.
  static Future<bool> requestNotificationPermission() async {
    if (!Platform.isAndroid && !Platform.isMacOS && !Platform.isIOS) return true;
    try {
      final granted = await _channel.invokeMethod<bool>('requestNotificationPermission');
      return granted ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<bool> hasNearbyWifiPermission() async {
    if (!Platform.isAndroid) return true;
    try {
      final granted = await _channel.invokeMethod<bool>('hasNearbyWifiPermission');
      return granted ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<bool> requestNearbyWifiPermission() async {
    if (!Platform.isAndroid) return true;
    try {
      final granted = await _channel.invokeMethod<bool>('requestNearbyWifiPermission');
      return granted ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<bool> isIgnoringBatteryOptimizations() async {
    if (!Platform.isAndroid) return true;
    try {
      final ignoring = await _channel.invokeMethod<bool>('isIgnoringBatteryOptimizations');
      return ignoring ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<bool> openBatteryOptimizationSettings() async {
    if (!Platform.isAndroid) return false;
    try {
      final opened = await _channel.invokeMethod<bool>('openBatteryOptimizationSettings');
      return opened ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<String> getDeviceManufacturer() async {
    if (!Platform.isAndroid) return '';
    try {
      final value = await _channel.invokeMethod<String>('getDeviceManufacturer');
      return value ?? '';
    } catch (_) {
      return '';
    }
  }

  // --- Android Hardware & System Channels (§8.2 & Appendix C.2) ---

  /// Acquires Android WifiManager.MulticastLock to receive UDP beacons and mDNS.
  static Future<bool> acquireMulticastLock() async {
    try {
      final res = await _channel.invokeMethod<bool>('acquireMulticastLock');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Returns true only when Android was explicitly built with the opt-in
  /// `ORG_GRADLE_PROJECT_peerboltAllFilesAccess=true` flag (false on all standardized releases).
  static Future<bool> isAllFilesAccessBuildEnabled() async {
    if (!Platform.isAndroid) return false;
    try {
      final res = await _channel.invokeMethod<bool>('isAllFilesAccessBuildEnabled');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Returns the virtual Android Scoped Storage default root (`mediastore://Download/PeerBolt`)
  /// on standardized Android 10+ builds, or `null` on legacy All Files builds / desktop.
  static Future<String?> getDefaultScopedDownloadUri() async {
    if (!Platform.isAndroid) return null;
    try {
      final res = await _channel.invokeMethod<String>('getDefaultScopedDownloadUri');
      final clean = res?.trim();
      return (clean != null && clean.isNotEmpty) ? clean : null;
    } catch (_) {
      return null;
    }
  }

  /// Launches the native pure-FOSS CameraX + ZXing QR scanner on Android and returns the raw payload.
  static Future<String?> scanQrCode({String? title, String? hint}) async {
    if (!Platform.isAndroid) return null;
    try {
      final res = await _channel.invokeMethod<String>('scanQrCode', {
        if (title != null && title.isNotEmpty) 'title': title,
        if (hint != null && hint.isNotEmpty) 'hint': hint,
      });
      final clean = res?.trim();
      return (clean != null && clean.isNotEmpty) ? clean : null;
    } catch (_) {
      return null;
    }
  }

  /// Returns true if Android has permission to write to public Downloads/PeerBolt.
  static Future<bool> hasStoragePermission() async {
    try {
      final res = await _channel.invokeMethod<bool>('hasStoragePermission');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Prompts the user to grant Android storage access for public Downloads/PeerBolt.
  static Future<bool> requestStoragePermission() async {
    try {
      final res = await _channel.invokeMethod<bool>('requestStoragePermission');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Opens Android's native document picker and resolves real filesystem paths
  /// without copying gigabyte files into app cache.
  static Future<List<String>> pickFilesZeroCopy() async {
    try {
      final res = await _channel.invokeListMethod<String>('pickFilesZeroCopy');
      return res ?? const <String>[];
    } catch (_) {
      return const <String>[];
    }
  }

  /// Opens Android's native document picker and returns real filesystem paths
  /// plus zero-copy staged `content://` FD tokens for opaque providers.
  static Future<PickedZeroCopyFiles> pickFilesZeroCopyRich() async {
    if (!Platform.isAndroid) return const PickedZeroCopyFiles();
    try {
      final raw = await _channel.invokeMapMethod<dynamic, dynamic>('pickFilesZeroCopyRich');
      if (raw == null) return const PickedZeroCopyFiles();
      final paths = (raw['paths'] as List<dynamic>?)
              ?.map((e) => e.toString().trim())
              .where((p) => p.isNotEmpty)
              .toList() ??
          const <String>[];
      final fdRefs = (raw['fdRefs'] as List<dynamic>?)
              ?.map((e) => StagedFdRef.fromChannelMap(e as Map<dynamic, dynamic>?))
              .whereType<StagedFdRef>()
              .toList() ??
          const <StagedFdRef>[];
      return PickedZeroCopyFiles(paths: paths, fdRefs: fdRefs);
    } catch (_) {
      return const PickedZeroCopyFiles();
    }
  }

  /// Atomically detaches staged Android `content://` FDs for immediate handoff to Rust `pb_ffi_send_to_peer`.
  static Future<List<FfiFdSourceItem>> detachStagedFds(List<String> tokens) async {
    if (!Platform.isAndroid || tokens.isEmpty) return const <FfiFdSourceItem>[];
    final raw = await _channel.invokeListMethod<dynamic>('detachStagedFds', {
      'tokens': tokens,
    });
    if (raw == null) return const <FfiFdSourceItem>[];
    return raw
        .map((e) => FfiFdSourceItem.fromChannelMap(e as Map<dynamic, dynamic>?))
        .whereType<FfiFdSourceItem>()
        .toList();
  }

  /// Closes and discards staged Android `content://` FDs when the user cancels or replaces a staged share.
  static Future<bool> releaseStagedFds(List<String> tokens) async {
    if (!Platform.isAndroid || tokens.isEmpty) return true;
    try {
      final res = await _channel.invokeMethod<bool>('releaseStagedFds', {
        'tokens': tokens,
      });
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Reads the OS clipboard with priority: copied files/folders -> image/screenshot bytes -> plain text.
  /// Clears the OS clipboard only if its current plain-text content still matches [expectedText] (#41f / F2).
  static Future<bool> clearClipboardIfMatches(String expectedText) async {
    if (expectedText.isEmpty) return false;
    try {
      final clip = await Clipboard.getData(Clipboard.kTextPlain);
      if (clip?.text != expectedText) {
        return false;
      }
      await Clipboard.setData(const ClipboardData(text: ''));
      return true;
    } catch (_) {
      return false;
    }
  }

  /// Builds the XDG autostart `.desktop` file path for Linux (#41f / F3).
  static String? resolveLinuxAutostartPath({
    Map<String, String>? env,
    String fileName = 'peerbolt.desktop',
  }) {
    final e = env ?? Platform.environment;
    final xdg = e['XDG_CONFIG_HOME']?.trim();
    if (xdg != null && xdg.isNotEmpty) {
      return '$xdg/autostart/$fileName';
    }
    final home = e['HOME']?.trim();
    if (home != null && home.isNotEmpty) {
      return '$home/.config/autostart/$fileName';
    }
    return null;
  }

  /// Generates XDG autostart `.desktop` file content for Linux (#41f / F3).
  static String buildLinuxAutostartDesktopEntry({
    required String execPath,
    String appName = 'PeerBolt',
  }) {
    final escapedExec = execPath.contains(' ') ? '"$execPath"' : execPath;
    return '[Desktop Entry]\n'
        'Type=Application\n'
        'Version=1.0\n'
        'Name=$appName\n'
        'Comment=Fast, encrypted local file transfer\n'
        'Exec=$escapedExec\n'
        'Terminal=false\n'
        'Categories=Network;FileTransfer;\n'
        'X-GNOME-Autostart-enabled=true\n';
  }

  /// Enables or disables desktop Launch at Login across Linux, Windows, and macOS (#41f / F3).
  static Future<bool> setLaunchAtLogin(bool enabled) async {
    if (Platform.isLinux) {
      final path = resolveLinuxAutostartPath();
      if (path == null) return false;
      try {
        final file = File(path);
        if (enabled) {
          await file.parent.create(recursive: true);
          await file.writeAsString(
            buildLinuxAutostartDesktopEntry(execPath: Platform.resolvedExecutable),
            flush: true,
          );
        } else if (await file.exists()) {
          await file.delete();
        }
        return true;
      } catch (_) {
        return false;
      }
    }
    if (Platform.isWindows || Platform.isMacOS) {
      try {
        final res = await _channel.invokeMethod<bool>(
          'setLaunchAtLogin',
          {'enabled': enabled},
        );
        return res ?? false;
      } catch (_) {
        return false;
      }
    }
    return false;
  }

  /// Queries whether desktop Launch at Login is currently enabled (#41f / F3).
  static Future<bool> isLaunchAtLoginEnabled() async {
    if (Platform.isLinux) {
      final path = resolveLinuxAutostartPath();
      if (path == null) return false;
      try {
        return await File(path).exists();
      } catch (_) {
        return false;
      }
    }
    if (Platform.isWindows || Platform.isMacOS) {
      try {
        final res = await _channel.invokeMethod<bool>('isLaunchAtLoginEnabled');
        return res ?? false;
      } catch (_) {
        return false;
      }
    }
    return false;
  }

  /// Writes plain UTF-8 text natively to the OS clipboard (works unfocused on Wayland/Android).
  static Future<bool> writeClipboardText(String text) async {
    if (text.isEmpty) return false;
    if (Platform.isAndroid || Platform.isLinux) {
      try {
        final ok = await _channel.invokeMethod<bool>(
          'writeClipboardText',
          {'text': text},
        );
        if (ok == true) return true;
      } catch (_) {}
    }
    try {
      await Clipboard.setData(ClipboardData(text: text));
      return true;
    } catch (_) {
      return false;
    }
  }

  /// Writes an image file at [filePath] into the OS system clipboard across Android, Linux, Windows, and macOS.
  static Future<bool> writeClipboardImage(String filePath) async {
    if (filePath.isEmpty) return false;
    if (!(Platform.isAndroid || Platform.isLinux || Platform.isWindows || Platform.isMacOS)) {
      return false;
    }
    try {
      return await _channel.invokeMethod<bool>(
            'writeClipboardImage',
            {'path': filePath},
          ) ??
          false;
    } catch (_) {
      return false;
    }
  }

  static Future<RichClipboardPayload> readRichClipboard() async {
    try {
      final raw = await _channel.invokeMapMethod<dynamic, dynamic>('readRichClipboard');
      final parsed = RichClipboardPayload.fromChannelMap(raw);
      if (!parsed.isEmpty) return parsed;
    } catch (_) {
      // Fall back to Flutter plain-text clipboard below
    }
    try {
      final clip = await Clipboard.getData(Clipboard.kTextPlain);
      final text = clip?.text;
      if (text != null && text.trim().isNotEmpty) {
        return RichClipboardPayload(kind: RichClipboardKind.text, text: text);
      }
    } catch (_) {}
    return const RichClipboardPayload();
  }

  /// Clears any temporary Android picker fallback copies once active sends finish.
  static Future<bool> clearPickerCache() async {
    if (!Platform.isAndroid) return true;
    try {
      final res = await _channel.invokeMethod<bool>('clearPickerCache');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Opens Android's native folder picker and resolves the real filesystem path.
  static Future<String?> pickDirectoryZeroCopy() async {
    try {
      return await _channel.invokeMethod<String>('pickDirectoryZeroCopy');
    } catch (_) {
      return null;
    }
  }

  /// Reads the real user-configured device name or manufacturer/model on Android.
  static Future<String?> getDeviceName() async {
    try {
      final name = await _channel.invokeMethod<String>('getDeviceName');
      return (name != null && name.trim().isNotEmpty) ? name.trim() : null;
    } catch (_) {
      return null;
    }
  }

  /// Reads the coarse Android release string (e.g. "Android 13") without build numbers.
  static Future<String?> getOsVersion() async {
    try {
      final ver = await _channel.invokeMethod<String>('getOsVersion');
      return (ver != null && ver.trim().isNotEmpty) ? ver.trim() : null;
    } catch (_) {
      return null;
    }
  }

  /// Returns public Downloads/PeerBolt path on Android and sandboxed macOS.
  static Future<String?> getPublicDownloadsDir() async {
    try {
      return await _channel.invokeMethod<String>('getPublicDownloadsDir');
    } catch (_) {
      return null;
    }
  }

  /// Opens macOS NSOpenPanel and returns `{path, bookmark}` with an app-scoped security bookmark.
  static Future<Map<String, String>?> pickDirectoryWithBookmark() async {
    if (!Platform.isMacOS) return null;
    try {
      final res = await _channel.invokeMapMethod<String, String>('pickDirectoryWithBookmark');
      return res;
    } catch (_) {
      return null;
    }
  }

  /// Resolves a saved macOS security-scoped bookmark and starts sandbox access for this session.
  static Future<Map<String, dynamic>?> resolveDirectoryBookmark(String bookmark) async {
    if (!Platform.isMacOS || bookmark.isEmpty) return null;
    try {
      return await _channel.invokeMapMethod<String, dynamic>(
        'resolveDirectoryBookmark',
        {'bookmark': bookmark},
      );
    } catch (_) {
      return null;
    }
  }

  /// Releases the active macOS security-scoped folder grant.
  static Future<bool> releaseDirectoryBookmark() async {
    if (!Platform.isMacOS) return true;
    try {
      final res = await _channel.invokeMethod<bool>('releaseDirectoryBookmark');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Releases Android WifiManager.MulticastLock when discovery is idle.
  static Future<bool> releaseMulticastLock() async {
    try {
      final res = await _channel.invokeMethod<bool>('releaseMulticastLock');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Starts the Android foreground transfer service (`dataSync|connectedDevice`).
  static Future<bool> startForegroundTransferService({
    String title = 'PeerBolt Active',
    String content = 'Transferring files...',
    int session = 0,
  }) async {
    try {
      final res = await _channel.invokeMethod<bool>(
        'startForegroundTransferService',
        {'title': title, 'content': content, 'session': session},
      );
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Updates the running Android foreground transfer notification in place (1 Hz, #29).
  static Future<bool> updateForegroundTransferNotification({
    required String title,
    required String content,
    required int progress,
    required int max,
    bool indeterminate = false,
    int session = 0,
  }) async {
    if (!Platform.isAndroid) return false;
    try {
      final res = await _channel.invokeMethod<bool>(
        'updateForegroundTransferNotification',
        {
          'title': title,
          'content': content,
          'progress': progress,
          'max': max,
          'indeterminate': indeterminate,
          'session': session,
        },
      );
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Stops the Android foreground transfer service on session completion.
  static Future<bool> stopForegroundTransferService() async {
    try {
      final res = await _channel.invokeMethod<bool>('stopForegroundTransferService');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Reads Android `PowerManager.getCurrentThermalStatus()` (API 29+, `#17`).
  /// Queries live Android `WifiInfo` telemetry (RSSI dBm, band, Wi-Fi standard, PHY rate) (#41d / C1).
  /// Starts an Android `LocalOnlyHotspot` and returns real SSID/passphrase/band/IP (#41d / C7-Android).
  static Future<LocalOnlyHotspotInfo> startLocalOnlyHotspot() async {
    final raw = await _channel.invokeMethod<dynamic>('startLocalOnlyHotspot');
    if (raw is Map) {
      return LocalOnlyHotspotInfo.fromJson(Map<String, dynamic>.from(raw));
    }
    throw Exception('LocalOnlyHotspot returned empty configuration');
  }

  /// Stops an active Android `LocalOnlyHotspot` reservation (#41d / C7-Android).
  static Future<bool> stopLocalOnlyHotspot() async {
    if (!Platform.isAndroid) return false;
    try {
      return await _channel.invokeMethod<bool>('stopLocalOnlyHotspot') ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<WifiLinkTelemetry?> getAndroidWifiInfo() async {
    if (!Platform.isAndroid) return null;
    try {
      final raw = await _channel.invokeMethod<dynamic>('getAndroidWifiInfo');
      return WifiLinkTelemetry.fromJson(raw);
    } catch (_) {
      return null;
    }
  }

  static Future<String> getAndroidThermalStatus() async {
    if (!Platform.isAndroid) return 'none';
    try {
      final res = await _channel.invokeMethod<String>('getThermalStatus');
      return res ?? 'none';
    } catch (_) {
      return 'none';
    }
  }

  /// Dims the Android activity window while keeping the screen awake during multi-GB transfers (`#17`).
  static Future<bool> setAndroidScreenDimmed(bool dim) async {
    if (!Platform.isAndroid) return false;
    try {
      final res = await _channel.invokeMethod<bool>('setScreenDimmed', {'dim': dim});
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Creates a 5 GHz Wi-Fi Direct group owner on supported devices (API 29+).
  static Future<Map<String, dynamic>?> createWifiDirect5GhzGroup() async {
    try {
      final res = await _channel.invokeMapMethod<String, dynamic>('createWifiDirect5GhzGroup');
      return res;
    } catch (_) {
      return null;
    }
  }

  /// Binds an existing socket descriptor to a designated Android Network handle.
  static Future<bool> bindSocketToNetwork(int netHandle, int fd) async {
    try {
      final res = await _channel.invokeMethod<bool>(
        'bindSocketToNetwork',
        {'netHandle': netHandle, 'fd': fd},
      );
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Creates an IS_PENDING = 1 MediaStore.Downloads entry and detaches raw file descriptor.
  static Future<Map<String, dynamic>?> openMediaStoreDownloadFd({
    required String displayName,
    String subdir = '',
  }) async {
    try {
      final res = await _channel.invokeMapMethod<String, dynamic>(
        'openMediaStoreDownloadFd',
        {'displayName': displayName, 'subdir': subdir},
      );
      return res;
    } catch (_) {
      return null;
    }
  }

  /// Triggers Android MediaScanner so received photos/videos appear in Gallery immediately.
  static Future<Map<String, String>> scanMediaFiles(List<String> paths) async {
    if (!Platform.isAndroid || paths.isEmpty) return const <String, String>{};
    try {
      final res = await _channel.invokeMapMethod<String, String>(
        'scanMediaFiles',
        {'paths': paths},
      );
      return res ?? const <String, String>{};
    } catch (_) {
      return const <String, String>{};
    }
  }

  /// Keeps Android discovery/listener alive in a lock-free standby FGS while visible.
  static Future<bool> syncAndroidTrustedPeers(List<TrustedPeerSyncMap> peers) async {
    if (!Platform.isAndroid) return false;
    try {
      return await _channel.invokeMethod<bool>('syncAndroidTrustedPeers', {'peers': peers}) ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<bool> startStandbyDiscoveryService() async {
    if (!Platform.isAndroid) return false;
    try {
      return await _channel.invokeMethod<bool>('startStandbyDiscoveryService') ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Posts a native OS notification on Android or Linux.
  static Future<bool> showNotification({
    required String title,
    required String body,
    bool urgent = false,
    int? id,
    int? session,
    List<NotificationActionMap>? actions,
    String? copyText,
  }) async {
    if (!(Platform.isAndroid || Platform.isLinux || Platform.isWindows || Platform.isMacOS)) return false;
    try {
      final res = await _channel.invokeMethod<bool>(
        'showNotification',
        {
          'title': title,
          'body': body,
          'urgent': urgent,
          if (id != null) 'id': id,
          if (session != null) 'session': session,
          if (actions != null && actions.isNotEmpty) 'actions': actions,
          if (copyText != null && copyText.isNotEmpty) 'copyText': copyText,
        },
      );
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<void> dismissNotification(int id) async {
    if (!(Platform.isAndroid || Platform.isLinux || Platform.isWindows || Platform.isMacOS) || id == 0) return;
    try {
      await _channel.invokeMethod<bool>('dismissNotification', {'id': id});
    } catch (_) {}
  }

  static Future<bool> isWindowFocused() async {
    if (!(Platform.isLinux || Platform.isWindows || Platform.isMacOS)) return true;
    try {
      return await _channel.invokeMethod<bool>('isWindowFocused') ?? true;
    } catch (_) {
      return true;
    }
  }

  /// Configures the native desktop system tray / menu-bar icon & close-to-tray behavior (#35).
  static Future<bool> configureSystemTray({
    required bool enabled,
    required String statusLabel,
    List<Map<String, String>>? clipboardPeers,
  }) async {
    if (!(Platform.isLinux || Platform.isWindows || Platform.isMacOS)) {
      return false;
    }
    try {
      final res = await _channel.invokeMethod<bool>(
        'configureSystemTray',
        {
          'enabled': enabled,
          'statusLabel': statusLabel,
          if (clipboardPeers != null) 'clipboardPeers': clipboardPeers,
        },
      );
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Restores and raises the desktop window when an incoming offer arrives in the background (#35).
  static Future<bool> bringWindowToFront() async {
    if (!(Platform.isLinux || Platform.isWindows || Platform.isMacOS)) {
      return false;
    }
    try {
      final res = await _channel.invokeMethod<bool>('bringWindowToFront');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Opens an `http://` or `https://` URL in the OS default browser (#34).
  static Future<bool> openUrl(String url) async {
    final trimmed = url.trim();
    final uri = Uri.tryParse(trimmed);
    if (uri == null || (uri.scheme != 'http' && uri.scheme != 'https')) {
      return false;
    }
    try {
      if (Platform.isAndroid || Platform.isMacOS) {
        final res = await _channel.invokeMethod<bool>('openUrl', {'url': trimmed});
        return res ?? false;
      } else if (Platform.isLinux) {
        await Process.start('xdg-open', [trimmed], mode: ProcessStartMode.detached);
        return true;
      } else if (Platform.isWindows) {
        await Process.start('explorer.exe', [trimmed], mode: ProcessStartMode.detached);
        return true;
      }
      return false;
    } catch (_) {
      return false;
    }
  }

  /// Resolves and opens a received file inside an Android Scoped Storage root
  /// (`mediastore://...` or SAF `content://.../tree/...`).
  static Future<bool> openScopedFile({
    required String rootUri,
    required String relativePath,
  }) async {
    if (!Platform.isAndroid || rootUri.isEmpty || relativePath.isEmpty) return false;
    try {
      final res = await _channel.invokeMethod<bool>('openScopedFile', {
        'rootUri': rootUri,
        'relativePath': relativePath,
      });
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Lists completed received files and folders under an Android Scoped Storage root.
  static Future<List<ScopedFileMap>> listScopedReceivedFiles(String rootUri) async {
    if (!Platform.isAndroid || rootUri.isEmpty) return const <ScopedFileMap>[];
    try {
      final raw = await _channel.invokeListMethod<dynamic>(
        'listScopedReceivedFiles',
        {'rootUri': rootUri},
      );
      if (raw == null) return const <ScopedFileMap>[];
      final out = <ScopedFileMap>[];
      for (final item in raw) {
        if (item is Map) {
          out.add(item.map((k, v) => MapEntry(k.toString(), v)));
        }
      }
      return out;
    } catch (_) {
      return const <ScopedFileMap>[];
    }
  }

  /// Deletes a completed MediaStore or SAF document URI (or `mediastore://` subfolder).
  static Future<bool> deleteScopedEntry(String uri) async {
    if (!Platform.isAndroid || uri.isEmpty) return false;
    try {
      final res = await _channel.invokeMethod<bool>('deleteScopedEntry', {'uri': uri});
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Copies a staged app-private clipboard file into an Android Scoped Storage root
  /// (`MediaStore.Downloads` or SAF tree) and returns the saved `content://` URI.
  static Future<String?> saveStagedFileToScopedStorage({
    required String sourcePath,
    required String rootUri,
    String? preferredFileName,
  }) async {
    if (!Platform.isAndroid || sourcePath.isEmpty || rootUri.isEmpty) return null;
    try {
      final res = await _channel.invokeMethod<String>('saveStagedFileToScopedStorage', {
        'sourcePath': sourcePath,
        'rootUri': rootUri,
        'preferredFileName': preferredFileName,
      });
      final clean = res?.trim();
      return (clean != null && clean.isNotEmpty) ? clean : null;
    } catch (_) {
      return null;
    }
  }

  /// Opens a received file in the OS default viewer.
  static Future<bool> openFile(String path) async {
    try {
      if (Platform.isAndroid) {
        final res = await _channel.invokeMethod<bool>('openFile', {'path': path});
        return res ?? false;
      } else if (Platform.isLinux) {
        await Process.start('xdg-open', [path], mode: ProcessStartMode.detached);
        return true;
      } else if (Platform.isMacOS) {
        final res = await _channel.invokeMethod<bool>('openFile', {'path': path});
        return res ?? false;
      } else if (Platform.isWindows) {
        final winPath = path.replaceAll('/', '\\');
        await Process.start('explorer.exe', [winPath], mode: ProcessStartMode.detached);
        return true;
      }
      return false;
    } catch (_) {
      return false;
    }
  }

  /// Opens a directory in the OS file manager.
  static Future<bool> openFolder(String path) async {
    try {
      if (Platform.isAndroid) {
        final res = await _channel.invokeMethod<bool>('openFolder', {'path': path});
        return res ?? false;
      } else if (Platform.isLinux) {
        await Process.start('xdg-open', [path], mode: ProcessStartMode.detached);
        return true;
      } else if (Platform.isMacOS) {
        final res = await _channel.invokeMethod<bool>('openFolder', {'path': path});
        return res ?? false;
      } else if (Platform.isWindows) {
        final winPath = path.replaceAll('/', '\\');
        await Process.start('explorer.exe', [winPath], mode: ProcessStartMode.detached);
        return true;
      }
      return false;
    } catch (_) {
      return false;
    }
  }

  /// Finalizes MediaStore entry by clearing IS_PENDING flag (setting to 0).
  static Future<bool> finalizeMediaStorePending(String uri) async {
    try {
      final res = await _channel.invokeMethod<bool>(
        'finalizeMediaStorePending',
        {'uri': uri},
      );
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  // --- Apple (iOS / macOS) Channels (§8.1 & Appendix C.1) ---

  /// Starts native Bonjour browse & advertise via Network.framework (`NWBrowser` / `NWListener`).
  static Future<bool> startBonjourDiscovery() async {
    try {
      final res = await _channel.invokeMethod<bool>('startBonjourDiscovery');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Stops native Bonjour discovery.
  static Future<bool> stopBonjourDiscovery() async {
    try {
      final res = await _channel.invokeMethod<bool>('stopBonjourDiscovery');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Joins a local peer hotspot via `NEHotspotConfiguration` with `joinOnce = true`.
  static Future<bool> joinQrHotspot(String ssid, String psk) async {
    try {
      final res = await _channel.invokeMethod<bool>(
        'joinQrHotspot',
        {'ssid': ssid, 'psk': psk},
      );
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Bridges native Network.framework P2P link (AWDL/Wi-Fi Aware) to the Rust loopback bridge.
  static Future<bool> openAwdlLoopbackBridge(int rustLoopbackPort, String authTokenHex) async {
    try {
      final res = await _channel.invokeMethod<bool>(
        'openAwdlLoopbackBridge',
        {'rustLoopbackPort': rustLoopbackPort, 'authTokenHex': authTokenHex},
      );
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Submits `BGContinuedProcessingTask` request on iOS 26+ to prevent background socket suspension.
  static Future<bool> beginContinuedProcessingTask() async {
    try {
      final res = await _channel.invokeMethod<bool>('beginContinuedProcessingTask');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }

  // --- Windows Channels (§8.3 & Appendix C.4) ---

  /// Probes and configures Windows Defender Firewall scoped rules.
  ///
  /// Tries the native COM rule check/install first, falling back on Windows to
  /// an elevated UAC `netsh` pass when running under a standard user account.
  static Future<bool> checkAndFixFirewallRules() async {
    try {
      final res = await _channel.invokeMethod<bool>('checkAndFixFirewallRules');
      if (res == true) return true;
      if (!Platform.isWindows) return false;
      final added = await WindowsFirewallHelper.addFirewallRulesElevated();
      if (!added) return false;
      return await WindowsFirewallHelper.checkStatus() ==
          WindowsFirewallStatus.allowed;
    } catch (_) {
      return false;
    }
  }

  // --- Hardware KeyWrap Channels (§5.1) ---

  /// Requests native platform (Android Keystore, iOS/macOS Keychain, Windows DPAPI)
  /// to wrap a 32-byte identity key hex string.
  static Future<String?> wrapIdentityKey(String rawKeyHex) async {
    try {
      final res = await _channel.invokeMethod<String>(
        'wrapIdentityKey',
        {'rawKeyHex': rawKeyHex},
      );
      return res;
    } catch (_) {
      return null;
    }
  }

  /// Requests native platform to unwrap an encrypted identity key hex string,
  /// preserving native error codes (e.g. `KEYWRAP_TAG_MISMATCH`) for recovery UI.
  static Future<({String? keyHex, String? errorCode, String? errorMessage})>
      unwrapIdentityKeyDetailed(String wrappedHex) async {
    try {
      final res = await _channel.invokeMethod<String>(
        'unwrapIdentityKey',
        {'wrappedHex': wrappedHex},
      );
      return (keyHex: res, errorCode: null, errorMessage: null);
    } on PlatformException catch (e) {
      return (keyHex: null, errorCode: e.code, errorMessage: e.message);
    } catch (e) {
      return (keyHex: null, errorCode: 'KEYUNWRAP_ERROR', errorMessage: e.toString());
    }
  }

  /// Requests native platform to unwrap an encrypted identity key hex string.
  static Future<String?> unwrapIdentityKey(String wrappedHex) async {
    final res = await unwrapIdentityKeyDetailed(wrappedHex);
    return res.keyHex;
  }

  /// Deletes the Android Keystore wrapping key alias during an explicit user-confirmed reset.
  static Future<bool> deleteIdentityKeyWrapKey() async {
    if (!Platform.isAndroid) return true;
    try {
      final res = await _channel.invokeMethod<bool>('deleteIdentityKeyWrapKey');
      return res ?? false;
    } catch (_) {
      return false;
    }
  }
}

