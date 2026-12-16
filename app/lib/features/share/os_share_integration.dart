// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../bridge_generated/models.dart';
import '../../bridge_generated/pb_ffi_bindings.dart';
import '../../core/engine_controller.dart';

/// State representation of OS Share, Drag-and-Drop, and Deep-Link Pairing (§14.2 Phase 7).
class OsShareState {
  /// File or folder paths queued to send via OS share sheet or desktop drag-and-drop.
  final List<String> pendingSharedPaths;

  /// Parsed pairing info from incoming peerbolt:// deep-link URI.
  final FfiQrInfo? pendingPairing;

  /// Error message if an incoming URI or shared file could not be parsed.
  final String? errorMessage;

  const OsShareState({
    this.pendingSharedPaths = const [],
    this.pendingPairing,
    this.errorMessage,
  });

  OsShareState copyWith({
    List<String>? pendingSharedPaths,
    FfiQrInfo? pendingPairing,
    String? errorMessage,
    bool clearPairing = false,
  }) {
    return OsShareState(
      pendingSharedPaths: pendingSharedPaths ?? this.pendingSharedPaths,
      pendingPairing: clearPairing ? null : (pendingPairing ?? this.pendingPairing),
      errorMessage: errorMessage,
    );
  }
}

/// Controller managing native OS share intents (iOS Share Extension, Android ACTION_SEND / ACTION_SEND_MULTIPLE),
/// desktop drag-and-drop file targets, and peerbolt://j?... deep-link pairing URIs (§8.1, §8.2, §14.2 Phase 7).
class OsShareAndDropController extends StateNotifier<OsShareState> {
  static const MethodChannel _shareChannel = MethodChannel('in.premansh.peerbolt/native');
  final PbFfiBindings _bindings;

  OsShareAndDropController(this._bindings) : super(const OsShareState()) {
    _initNativeListeners();
  }

  void _initNativeListeners() {
    _shareChannel.setMethodCallHandler((call) async {
      switch (call.method) {
        case 'onSharedFiles':
          final rawPaths = call.arguments;
          if (rawPaths is List) {
            final paths = rawPaths.map((e) => e.toString()).toList();
            handleIncomingSharedFiles(paths);
          }
          break;
        case 'onDeepLink':
          final uriStr = call.arguments?.toString();
          if (uriStr != null) {
            handleDeepLink(uriStr);
          }
          break;
        default:
          break;
      }
    });
  }

  /// Handles incoming OS share intents or desktop drag-and-drop target paths.
  void handleIncomingSharedFiles(List<String> paths) {
    if (paths.isEmpty) return;
    final cleanPaths = paths
        .map((p) => p.trim())
        .where((p) => p.isNotEmpty)
        .toList();

    if (cleanPaths.isNotEmpty) {
      final updated = List<String>.from(state.pendingSharedPaths)..addAll(cleanPaths);
      state = state.copyWith(pendingSharedPaths: updated.toSet().toList(), errorMessage: null);
      if (kDebugMode) {
        print('[OsShareAndDrop] Queued ${cleanPaths.length} shared path(s) for sending');
      }
    }
  }

  /// Handles incoming deep-link pairing URIs (e.g. peerbolt://j?... or peerbolt://p?...).
  void handleDeepLink(String urlString) {
    final trimmed = urlString.trim();
    if (!trimmed.startsWith('peerbolt://')) {
      state = state.copyWith(errorMessage: 'Invalid pairing URI scheme (expected peerbolt://)');
      return;
    }

    try {
      final qrInfo = _bindings.parseQrUri(trimmed);
      state = state.copyWith(pendingPairing: qrInfo, errorMessage: null);
      if (kDebugMode) {
        print('[OsShareAndDrop] Parsed deep-link pairing URI for peer ${qrInfo.peerIdHex}');
      }
    } catch (e) {
      state = state.copyWith(errorMessage: 'Failed to parse pairing URI: $e');
    }
  }

  /// Clears the pending shared file queue once send session has started or cancelled.
  void clearSharedFiles() {
    state = state.copyWith(pendingSharedPaths: const []);
  }

  /// Consumes and clears the pending deep-link pairing target.
  FfiQrInfo? consumePairingTarget() {
    final target = state.pendingPairing;
    if (target != null) {
      state = state.copyWith(clearPairing: true);
    }
    return target;
  }
}

/// Global provider for OS Share & Drop Controller.
final osShareControllerProvider =
    StateNotifierProvider<OsShareAndDropController, OsShareState>((ref) {
  final engineService = ref.watch(engineServiceProvider);
  return OsShareAndDropController(engineService.bindings);
});

