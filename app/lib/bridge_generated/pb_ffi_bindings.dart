// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';
import 'package:ffi/ffi.dart';
import '../core/share_intent_model.dart';
import 'models.dart';

// Native function typedefs for FFI bindings
typedef _NativeFreeString = Void Function(Pointer<Utf8>);
typedef _DartFreeString = void Function(Pointer<Utf8>);

typedef _NativeEngineInit = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartEngineInit = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeEngineDispose = Pointer<Utf8> Function();
typedef _DartEngineDispose = Pointer<Utf8> Function();

typedef _NativeEngineLocalPort = Int32 Function();
typedef _DartEngineLocalPort = int Function();

typedef _NativeStartDiscovery = Pointer<Utf8> Function();
typedef _DartStartDiscovery = Pointer<Utf8> Function();

typedef _NativeStopDiscovery = Pointer<Utf8> Function();
typedef _DartStopDiscovery = Pointer<Utf8> Function();

typedef _NativeSetVisibility = Pointer<Utf8> Function(Uint8, Uint64);
typedef _DartSetVisibility = Pointer<Utf8> Function(int, int);

typedef _NativeScanInterfaces = Pointer<Utf8> Function();
typedef _DartScanInterfaces = Pointer<Utf8> Function();

typedef _NativeSendToPeer = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartSendToPeer = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeSendMemoryBlob = Pointer<Utf8> Function(Pointer<Utf8>, Pointer<Uint8>, Size);
typedef _DartSendMemoryBlob = Pointer<Utf8> Function(Pointer<Utf8>, Pointer<Uint8>, int);

typedef _NativeAcceptOffer = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartAcceptOffer = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeDeclineOffer = Pointer<Utf8> Function(Uint32, Bool);
typedef _DartDeclineOffer = Pointer<Utf8> Function(int, bool);

typedef _NativeConfirmSas = Pointer<Utf8> Function(Uint32, Bool);
typedef _DartConfirmSas = Pointer<Utf8> Function(int, bool);

typedef _NativeCancelSession = Pointer<Utf8> Function(Uint32, Bool);
typedef _DartCancelSession = Pointer<Utf8> Function(int, bool);

typedef _NativeGenerateQrUri = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartGenerateQrUri = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeParseQrUri = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartParseQrUri = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativePollNextEvent = Pointer<Utf8> Function();
typedef _DartPollNextEvent = Pointer<Utf8> Function();

typedef _NativeLatestProgressTick = Pointer<Utf8> Function();
typedef _DartLatestProgressTick = Pointer<Utf8> Function();

typedef _NativeGetDiagnostics = Pointer<Utf8> Function();
typedef _DartGetDiagnostics = Pointer<Utf8> Function();

typedef _NativeListTrustedPeers = Pointer<Utf8> Function();
typedef _DartListTrustedPeers = Pointer<Utf8> Function();

typedef _NativeSetPeerTrust = Pointer<Utf8> Function(Pointer<Utf8>, Uint8);
typedef _DartSetPeerTrust = Pointer<Utf8> Function(Pointer<Utf8>, int);

typedef _NativeSetPeerPolicy = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartSetPeerPolicy = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeClipboardPendingDir = Pointer<Utf8> Function();
typedef _DartClipboardPendingDir = Pointer<Utf8> Function();

typedef _NativeSweepClipboardPending = Pointer<Utf8> Function(Uint64);
typedef _DartSweepClipboardPending = Pointer<Utf8> Function(int);

typedef _NativeForgetPeer = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartForgetPeer = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeListPartialTransfers = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartListPartialTransfers = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeDeletePartialTransfer = Pointer<Utf8> Function(Pointer<Utf8>, Pointer<Utf8>);
typedef _DartDeletePartialTransfer = Pointer<Utf8> Function(Pointer<Utf8>, Pointer<Utf8>);

typedef _NativeLoopbackBridgeBind = Pointer<Utf8> Function();
typedef _DartLoopbackBridgeBind = Pointer<Utf8> Function();

typedef _NativeBindSocketToNetwork = Int32 Function(Uint64, Int32);
typedef _DartBindSocketToNetwork = int Function(int, int);

typedef _NativeCheckNetworkBlockedReason = Uint32 Function(Int32);
typedef _DartCheckNetworkBlockedReason = int Function(int);

typedef _NativeWrapIdentityKey = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartWrapIdentityKey = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeUnwrapIdentityKey = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartUnwrapIdentityKey = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeProbePeer = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartProbePeer = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeTestLinkSpeed = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartTestLinkSpeed = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativePairPeer = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartPairPeer = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeSetUnredactedLogging = Pointer<Utf8> Function(Bool);
typedef _DartSetUnredactedLogging = Pointer<Utf8> Function(bool);

typedef _NativeSetThermalState = Void Function(Uint8);
typedef _DartSetThermalState = void Function(int);

typedef _NativeAppendLog = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _DartAppendLog = Pointer<Utf8> Function(Pointer<Utf8>);

typedef _NativeIsTelemetryCompiledOut = Bool Function();
typedef _DartIsTelemetryCompiledOut = bool Function();

typedef _NativeVerifyManifestEd25519 = Bool Function(
    Pointer<Utf8>, Pointer<Utf8>, Pointer<Utf8>);
typedef _DartVerifyManifestEd25519 = bool Function(
    Pointer<Utf8>, Pointer<Utf8>, Pointer<Utf8>);

/// Low-level C-ABI FFI bindings for PeerBolt (`libpeerbolt_ffi`).
///
/// Binds all `pb_ffi_*` exported C functions, marshals UTF-8 C-strings safely,
/// and guarantees that returned pointers are freed via `pb_ffi_free_string`.
class PbFfiBindings {
  final DynamicLibrary _lib;

  late final _DartFreeString _freeString;
  late final _DartEngineInit _engineInit;
  late final _DartEngineDispose _engineDispose;
  late final _DartEngineLocalPort _engineLocalPort;
  late final _DartStartDiscovery _startDiscovery;
  late final _DartStopDiscovery _stopDiscovery;
  late final _DartSetVisibility _setVisibility;
  late final _DartScanInterfaces _scanInterfaces;
  late final _DartSendToPeer _sendToPeer;
  late final _DartSendMemoryBlob _sendMemoryBlob;
  late final _DartAcceptOffer _acceptOffer;
  late final _DartDeclineOffer _declineOffer;
  late final _DartConfirmSas _confirmSas;
  late final _DartCancelSession _cancelSession;
  late final _DartGenerateQrUri _generateQrUri;
  late final _DartParseQrUri _parseQrUri;
  late final _DartPollNextEvent _pollNextEvent;
  late final _DartLatestProgressTick _latestProgressTick;
  late final _DartGetDiagnostics _getDiagnostics;
  late final _DartListTrustedPeers _listTrustedPeers;
  late final _DartSetPeerTrust _setPeerTrust;
  late final _DartSetPeerPolicy _setPeerPolicy;
  late final _DartClipboardPendingDir _clipboardPendingDir;
  late final _DartSweepClipboardPending _sweepClipboardPending;
  late final _DartForgetPeer _forgetPeer;
  late final _DartListPartialTransfers _listPartialTransfers;
  late final _DartDeletePartialTransfer _deletePartialTransfer;
  late final _DartLoopbackBridgeBind _loopbackBridgeBind;
  late final _DartBindSocketToNetwork _bindSocketToNetwork;
  late final _DartCheckNetworkBlockedReason _checkNetworkBlockedReason;
  late final _DartWrapIdentityKey _wrapIdentityKey;
  late final _DartUnwrapIdentityKey _unwrapIdentityKey;
  late final _DartProbePeer _probePeer;
  late final _DartTestLinkSpeed _testLinkSpeed;
  late final _DartPairPeer _pairPeer;
  late final _DartSetUnredactedLogging _setUnredactedLogging;
  _DartSetThermalState? _setThermalState;
  late final _DartAppendLog _appendLog;
  late final _DartIsTelemetryCompiledOut _isTelemetryCompiledOut;
  _DartVerifyManifestEd25519? _verifyManifestEd25519;

  PbFfiBindings([DynamicLibrary? lib]) : _lib = lib ?? _loadLibrary() {
    _freeString = _lib.lookupFunction<_NativeFreeString, _DartFreeString>('pb_ffi_free_string');
    _engineInit = _lib.lookupFunction<_NativeEngineInit, _DartEngineInit>('pb_ffi_engine_init');
    _engineDispose = _lib.lookupFunction<_NativeEngineDispose, _DartEngineDispose>('pb_ffi_engine_dispose');
    _engineLocalPort = _lib.lookupFunction<_NativeEngineLocalPort, _DartEngineLocalPort>('pb_ffi_engine_local_port');
    _startDiscovery = _lib.lookupFunction<_NativeStartDiscovery, _DartStartDiscovery>('pb_ffi_start_discovery');
    _stopDiscovery = _lib.lookupFunction<_NativeStopDiscovery, _DartStopDiscovery>('pb_ffi_stop_discovery');
    _setVisibility = _lib.lookupFunction<_NativeSetVisibility, _DartSetVisibility>('pb_ffi_set_visibility');
    _scanInterfaces = _lib.lookupFunction<_NativeScanInterfaces, _DartScanInterfaces>('pb_ffi_scan_interfaces');
    _sendToPeer = _lib.lookupFunction<_NativeSendToPeer, _DartSendToPeer>('pb_ffi_send_to_peer');
    _sendMemoryBlob = _lib.lookupFunction<_NativeSendMemoryBlob, _DartSendMemoryBlob>('pb_ffi_send_memory_blob');
    _acceptOffer = _lib.lookupFunction<_NativeAcceptOffer, _DartAcceptOffer>('pb_ffi_accept_offer');
    _declineOffer = _lib.lookupFunction<_NativeDeclineOffer, _DartDeclineOffer>('pb_ffi_decline_offer');
    _confirmSas = _lib.lookupFunction<_NativeConfirmSas, _DartConfirmSas>('pb_ffi_confirm_sas');
    _cancelSession = _lib.lookupFunction<_NativeCancelSession, _DartCancelSession>('pb_ffi_cancel_session');
    _generateQrUri = _lib.lookupFunction<_NativeGenerateQrUri, _DartGenerateQrUri>('pb_ffi_generate_qr_uri');
    _parseQrUri = _lib.lookupFunction<_NativeParseQrUri, _DartParseQrUri>('pb_ffi_parse_qr_uri');
    _pollNextEvent = _lib.lookupFunction<_NativePollNextEvent, _DartPollNextEvent>('pb_ffi_poll_next_event');
    _latestProgressTick = _lib.lookupFunction<_NativeLatestProgressTick, _DartLatestProgressTick>('pb_ffi_latest_progress_tick');
    _getDiagnostics = _lib.lookupFunction<_NativeGetDiagnostics, _DartGetDiagnostics>('pb_ffi_get_diagnostics');
    _listTrustedPeers = _lib.lookupFunction<_NativeListTrustedPeers, _DartListTrustedPeers>('pb_ffi_list_trusted_peers');
    _setPeerTrust = _lib.lookupFunction<_NativeSetPeerTrust, _DartSetPeerTrust>('pb_ffi_set_peer_trust');
    _setPeerPolicy = _lib.lookupFunction<_NativeSetPeerPolicy, _DartSetPeerPolicy>('pb_ffi_set_peer_policy');
    _clipboardPendingDir = _lib.lookupFunction<_NativeClipboardPendingDir, _DartClipboardPendingDir>('pb_ffi_clipboard_pending_dir');
    _sweepClipboardPending = _lib.lookupFunction<_NativeSweepClipboardPending, _DartSweepClipboardPending>('pb_ffi_sweep_clipboard_pending');
    _forgetPeer = _lib.lookupFunction<_NativeForgetPeer, _DartForgetPeer>('pb_ffi_forget_peer');
    _listPartialTransfers = _lib.lookupFunction<_NativeListPartialTransfers, _DartListPartialTransfers>('pb_ffi_list_partial_transfers');
    _deletePartialTransfer = _lib.lookupFunction<_NativeDeletePartialTransfer, _DartDeletePartialTransfer>('pb_ffi_delete_partial_transfer');
    _loopbackBridgeBind = _lib.lookupFunction<_NativeLoopbackBridgeBind, _DartLoopbackBridgeBind>('pb_ffi_loopback_bridge_bind');
    _bindSocketToNetwork = _lib.lookupFunction<_NativeBindSocketToNetwork, _DartBindSocketToNetwork>('pb_ffi_bind_socket_to_network');
    _checkNetworkBlockedReason = _lib.lookupFunction<_NativeCheckNetworkBlockedReason, _DartCheckNetworkBlockedReason>('pb_ffi_check_network_blocked_reason');
    _wrapIdentityKey = _lib.lookupFunction<_NativeWrapIdentityKey, _DartWrapIdentityKey>('pb_ffi_wrap_identity_key');
    _unwrapIdentityKey = _lib.lookupFunction<_NativeUnwrapIdentityKey, _DartUnwrapIdentityKey>('pb_ffi_unwrap_identity_key');
    _probePeer = _lib.lookupFunction<_NativeProbePeer, _DartProbePeer>('pb_ffi_probe_peer');
    _testLinkSpeed = _lib.lookupFunction<_NativeTestLinkSpeed, _DartTestLinkSpeed>('pb_ffi_test_link_speed');
    _pairPeer = _lib.lookupFunction<_NativePairPeer, _DartPairPeer>('pb_ffi_pair_peer');
    _setUnredactedLogging = _lib.lookupFunction<_NativeSetUnredactedLogging, _DartSetUnredactedLogging>('pb_ffi_set_unredacted_logging');
    try {
      _setThermalState = _lib.lookupFunction<_NativeSetThermalState, _DartSetThermalState>('pb_ffi_set_thermal_state');
    } catch (_) {
      _setThermalState = null;
    }
    _appendLog = _lib.lookupFunction<_NativeAppendLog, _DartAppendLog>('pb_ffi_append_log');
    _isTelemetryCompiledOut = _lib.lookupFunction<_NativeIsTelemetryCompiledOut, _DartIsTelemetryCompiledOut>('pb_ffi_is_telemetry_compiled_out');
    try {
      _verifyManifestEd25519 = _lib.lookupFunction<_NativeVerifyManifestEd25519, _DartVerifyManifestEd25519>('pb_ffi_verify_manifest_ed25519');
    } catch (_) {
      _verifyManifestEd25519 = null;
    }
  }

  static DynamicLibrary _loadLibrary() {
    final exeDir = File(Platform.resolvedExecutable).parent.path;
    if (Platform.isLinux) {
      final candidates = [
        '$exeDir/lib/libpeerbolt_ffi.so',
        '$exeDir/libpeerbolt_ffi.so',
        '../core/target/release/libpeerbolt_ffi.so',
        '../../core/target/release/libpeerbolt_ffi.so',
        'libpeerbolt_ffi.so',
      ];
      for (final path in candidates) {
        if (File(path).existsSync()) {
          return DynamicLibrary.open(path);
        }
      }
      return DynamicLibrary.open('libpeerbolt_ffi.so');
    } else if (Platform.isAndroid) {
      return DynamicLibrary.open('libpeerbolt_ffi.so');
    } else if (Platform.isMacOS) {
      final candidates = [
        '$exeDir/../Frameworks/libpeerbolt_ffi.dylib',
        '$exeDir/libpeerbolt_ffi.dylib',
        '../core/target/release/libpeerbolt_ffi.dylib',
        '../../core/target/release/libpeerbolt_ffi.dylib',
        'libpeerbolt_ffi.dylib',
      ];
      for (final path in candidates) {
        if (File(path).existsSync()) {
          return DynamicLibrary.open(path);
        }
      }
      return DynamicLibrary.process();
    } else if (Platform.isIOS) {
      return DynamicLibrary.process();
    } else if (Platform.isWindows) {
      final candidates = [
        '$exeDir\\peerbolt_ffi.dll',
        '../core/target/release/peerbolt_ffi.dll',
        '../../core/target/release/peerbolt_ffi.dll',
        'peerbolt_ffi.dll',
      ];
      for (final path in candidates) {
        if (File(path).existsSync()) {
          return DynamicLibrary.open(path);
        }
      }
      return DynamicLibrary.open('peerbolt_ffi.dll');
    }
    throw UnsupportedError('Unsupported operating system: ${Platform.operatingSystem}');
  }

  // --- Safe C-string execution helper ---
  dynamic _invokeJson(Pointer<Utf8> Function() fn) {
    final ptr = fn();
    if (ptr == nullptr) return null;
    try {
      final str = ptr.toDartString();
      final map = jsonDecode(str) as Map<String, dynamic>;
      if (map.containsKey('ok')) {
        return map['ok'];
      } else if (map.containsKey('err')) {
        throw FfiCoreError.fromJson(map['err'] as Map<String, dynamic>);
      }
      return map;
    } finally {
      _freeString(ptr);
    }
  }

  // --- Public API Methods ---

  /// Initializes the process-wide engine singleton.
  String engineInit(FfiEngineConfig config) {
    final configJson = jsonEncode(config.toJson());
    final cstr = configJson.toNativeUtf8();
    try {
      final res = _invokeJson(() => _engineInit(cstr));
      return res as String;
    } finally {
      calloc.free(cstr);
    }
  }

  /// Disposes the process-wide engine singleton.
  void engineDispose() {
    _invokeJson(() => _engineDispose());
  }

  /// Returns the bound local TCP listener port, or -1 if stopped.
  int engineLocalPort() => _engineLocalPort();

  /// Starts discovery services (mDNS & UDP beacons).
  void startDiscovery() {
    _invokeJson(() => _startDiscovery());
  }

  /// Stops discovery services.
  void stopDiscovery() {
    _invokeJson(() => _stopDiscovery());
  }

  /// Sets node visibility with optional expiration duration.
  void setVisibility(FfiVisibilityMode mode, {int durationSecs = 0}) {
    int modeU8 = 1;
    switch (mode) {
      case FfiVisibilityMode.everyone:
        modeU8 = 0;
        break;
      case FfiVisibilityMode.contacts:
        modeU8 = 1;
        break;
      case FfiVisibilityMode.hidden:
        modeU8 = 2;
        break;
    }
    _invokeJson(() => _setVisibility(modeU8, durationSecs));
  }

  /// Scans local network interfaces and returns classification information.
  List<FfiInterfaceInfo> scanInterfaces() {
    final res = _invokeJson(() => _scanInterfaces()) as List<dynamic>?;
    return res?.map((e) => FfiInterfaceInfo.fromJson(e as Map<String, dynamic>)).toList() ?? [];
  }

  /// Initiates an outgoing zero-copy file transfer session from local paths and/or detached Unix FDs.
  int sendToPeer({
    required List<String> targetAddrs,
    List<String> sourcePaths = const [],
    List<FfiFdSourceItem> fdItems = const [],
    String? qrUri,
    bool isClipboard = false,
  }) {
    final body = jsonEncode({
      'target_addrs': targetAddrs,
      'source_paths': sourcePaths,
      if (fdItems.isNotEmpty) 'fd_items': fdItems.map((e) => e.toJson()).toList(),
      if (qrUri != null) 'qr_uri': qrUri,
      if (isClipboard) 'is_clipboard': true,
    });
    final cstr = body.toNativeUtf8();
    try {
      final res = _invokeJson(() => _sendToPeer(cstr));
      return (res as num).toInt();
    } finally {
      calloc.free(cstr);
    }
  }

  /// Initiates an outgoing transfer directly from an in-memory byte buffer
  /// (e.g., Quick Text or clipboard screenshot) with zero sender temp files.
  int sendMemoryBlob({
    required List<String> targetAddrs,
    required String name,
    required Uint8List bytes,
    int mtimeNs = 0,
    String? qrUri,
    bool isClipboard = false,
  }) {
    final meta = jsonEncode({
      'target_addrs': targetAddrs,
      'name': name,
      'mtime_ns': mtimeNs,
      if (qrUri != null) 'qr_uri': qrUri,
      if (isClipboard) 'is_clipboard': true,
    });
    final metaCstr = meta.toNativeUtf8();
    final Pointer<Uint8> dataPtr =
        bytes.isEmpty ? nullptr : calloc<Uint8>(bytes.length);
    try {
      if (bytes.isNotEmpty) {
        dataPtr.asTypedList(bytes.length).setAll(0, bytes);
      }
      final res = _invokeJson(() => _sendMemoryBlob(metaCstr, dataPtr, bytes.length));
      return (res as num).toInt();
    } finally {
      calloc.free(metaCstr);
      if (dataPtr != nullptr) {
        calloc.free(dataPtr);
      }
    }
  }

  /// Accepts an incoming file transfer offer.
  void acceptOffer({
    required int session,
    String? destDir,
    FfiCollisionPolicy collisionPolicy = FfiCollisionPolicy.autoRename,
  }) {
    final body = jsonEncode({
      'session': session,
      if (destDir != null) 'dest_dir': destDir,
      'collision_policy': collisionPolicy.toJson(),
    });
    final cstr = body.toNativeUtf8();
    try {
      _invokeJson(() => _acceptOffer(cstr));
    } finally {
      calloc.free(cstr);
    }
  }

  /// Declines an incoming file transfer offer, with optional blocking.
  void declineOffer(int session, {bool blockPeer = false}) {
    _invokeJson(() => _declineOffer(session, blockPeer));
  }

  /// Submits SAS code match confirmation for an active session.
  void confirmSas(int session, bool matches) {
    _invokeJson(() => _confirmSas(session, matches));
  }

  /// Cancels an active file transfer session.
  void cancelSession(int session, {bool deletePartial = false}) {
    _invokeJson(() => _cancelSession(session, deletePartial));
  }

  /// Generates a single-use QR pairing payload URI string.
  String generateQrUri({
    required String ssid,
    required String psk,
    required String sec,
    required String ip,
    required int ttlSecs,
  }) {
    final body = jsonEncode({
      'ssid': ssid,
      'psk': psk,
      'sec': sec,
      'ip': ip,
      'ttl_secs': ttlSecs,
    });
    final cstr = body.toNativeUtf8();
    try {
      final res = _invokeJson(() => _generateQrUri(cstr));
      return res as String;
    } finally {
      calloc.free(cstr);
    }
  }

  /// Parses an `peerbolt://j?...` QR pairing URI into structured parameters.
  FfiQrInfo parseQrUri(String uri) {
    final cstr = uri.toNativeUtf8();
    try {
      final res = _invokeJson(() => _parseQrUri(cstr)) as Map<String, dynamic>;
      return FfiQrInfo.fromJson(res);
    } finally {
      calloc.free(cstr);
    }
  }

  /// Non-blocking drain of next available discrete event.
  FfiEngineEvent? pollNextEvent() {
    final ptr = _pollNextEvent();
    if (ptr == nullptr) return null;
    try {
      final str = ptr.toDartString();
      final map = jsonDecode(str) as Map<String, dynamic>;
      return FfiEngineEvent.fromJson(map);
    } finally {
      _freeString(ptr);
    }
  }

  /// Non-blocking read of the latest 10 Hz progress tick.
  FfiProgressTick? latestProgressTick() {
    final ptr = _latestProgressTick();
    if (ptr == nullptr) return null;
    try {
      final str = ptr.toDartString();
      final map = jsonDecode(str) as Map<String, dynamic>;
      return FfiProgressTick.fromJson(map);
    } finally {
      _freeString(ptr);
    }
  }

  /// Exports recorded diagnostics buffer as a JSON string or object.
  dynamic getDiagnostics() {
    return _invokeJson(() => _getDiagnostics());
  }

  /// Lists all trusted peer records.
  List<FfiTrustedPeer> listTrustedPeers() {
    final res = _invokeJson(() => _listTrustedPeers()) as List<dynamic>?;
    return res?.map((e) => FfiTrustedPeer.fromJson(e as Map<String, dynamic>)).toList() ?? [];
  }

  /// Sets or updates the trust classification level for a peer.
  void setPeerTrust(String peerId, FfiTrustLevel level) {
    final cstr = peerId.toNativeUtf8();
    try {
      _invokeJson(() => _setPeerTrust(cstr, level.value));
    } finally {
      calloc.free(cstr);
    }
  }

  /// Updates granular per-device auto-accept & clipboard toggles for a trusted peer.
  void setPeerPolicy({
    required String peerId,
    required bool autoAcceptFiles,
    required bool autoAcceptClipboard,
    required bool autoCopyClipboard,
    int? maxSessionBytes,
  }) {
    final body = jsonEncode({
      'peer_id': peerId,
      'auto_accept_files': autoAcceptFiles,
      'auto_accept_clipboard': autoAcceptClipboard,
      'auto_copy_clipboard': autoCopyClipboard,
      if (maxSessionBytes != null) 'max_session_bytes': maxSessionBytes,
    });
    final cstr = body.toNativeUtf8();
    try {
      _invokeJson(() => _setPeerPolicy(cstr));
    } finally {
      calloc.free(cstr);
    }
  }

  /// Returns the private staging directory for ephemeral clipboard transfers.
  String clipboardPendingDir() {
    final res = _invokeJson(() => _clipboardPendingDir());
    return res as String;
  }

  /// Sweeps expired files in `clipboard_pending/` older than `maxAgeSecs`.
  int sweepClipboardPending({int maxAgeSecs = 900}) {
    final res = _invokeJson(() => _sweepClipboardPending(maxAgeSecs));
    return (res as num?)?.toInt() ?? 0;
  }

  /// Removes a peer from the trust store.
  bool forgetPeer(String peerId) {
    final cstr = peerId.toNativeUtf8();
    try {
      final res = _invokeJson(() => _forgetPeer(cstr));
      return res as bool? ?? true;
    } finally {
      calloc.free(cstr);
    }
  }

  /// Lists incomplete partial transfers in `destDir`.
  List<FfiPartialTransfer> listPartialTransfers(String destDir) {
    final cstr = destDir.toNativeUtf8();
    try {
      final res = _invokeJson(() => _listPartialTransfers(cstr)) as List<dynamic>?;
      return res?.map((e) => FfiPartialTransfer.fromJson(e as Map<String, dynamic>)).toList() ?? [];
    } finally {
      calloc.free(cstr);
    }
  }

  /// Deletes a partial `.part` file in `destDir`.
  void deletePartialTransfer(String destDir, String partFileName) {
    final cDir = destDir.toNativeUtf8();
    final cFile = partFileName.toNativeUtf8();
    try {
      _invokeJson(() => _deletePartialTransfer(cDir, cFile));
    } finally {
      calloc.free(cDir);
      calloc.free(cFile);
    }
  }

  /// Binds the loopback bridge endpoint on `127.0.0.1:0` (§8.1).
  LoopbackBindResult loopbackBridgeBind() {
    final res = _invokeJson(() => _loopbackBridgeBind()) as Map<String, dynamic>;
    return LoopbackBindResult.fromJson(res);
  }

  /// Binds an existing socket descriptor to a designated Android Network handle (§8.2).
  int bindSocketToNetwork(int networkHandle, int socketFd) {
    return _bindSocketToNetwork(networkHandle, socketFd);
  }

  /// Checks the network blocked reason for a socket (Android 17+ §8.2).
  int checkNetworkBlockedReason(int socketFd) {
    return _checkNetworkBlockedReason(socketFd);
  }

  /// Wraps a 32-byte secret key hex string with hardware-backed key protection (§5.1).
  String wrapIdentityKey(String rawKeyHex) {
    final cstr = rawKeyHex.toNativeUtf8();
    try {
      final res = _invokeJson(() => _wrapIdentityKey(cstr));
      return res as String;
    } finally {
      calloc.free(cstr);
    }
  }

  /// Unwraps an encrypted identity key hex string back into the raw 32-byte secret key hex (§5.1).
  String unwrapIdentityKey(String wrappedHex) {
    final cstr = wrappedHex.toNativeUtf8();
    try {
      final res = _invokeJson(() => _unwrapIdentityKey(cstr));
      return res as String;
    } finally {
      calloc.free(cstr);
    }
  }

  /// Probes candidate `ip:port` addresses for reachability, RTT, and peer metadata.
  FfiPeerProbeResult probePeer({
    required List<String> targetAddrs,
    int timeoutMs = 3500,
  }) {
    final payload = jsonEncode({
      'target_addrs': targetAddrs,
      'timeout_ms': timeoutMs,
    });
    final cstr = payload.toNativeUtf8();
    try {
      final res = _invokeJson(() => _probePeer(cstr)) as Map<String, dynamic>;
      return FfiPeerProbeResult.fromJson(res);
    } finally {
      calloc.free(cstr);
    }
  }

  /// Runs an authenticated, memory-only link speed test against candidate `ip:port` addresses (#41c / B10).
  FfiLinkSpeedTestResult testLinkSpeed({
    required List<String> targetAddrs,
    int durationMs = 3000,
  }) {
    final payload = jsonEncode({
      'target_addrs': targetAddrs,
      'duration_ms': durationMs,
    });
    final cstr = payload.toNativeUtf8();
    try {
      final res = _invokeJson(() => _testLinkSpeed(cstr)) as Map<String, dynamic>;
      return FfiLinkSpeedTestResult.fromJson(res);
    } finally {
      calloc.free(cstr);
    }
  }

  /// Initiates zero-file mutual SAS pairing that promotes both peers to Trusted.
  int pairPeer({
    required List<String> targetAddrs,
    String? qrUri,
  }) {
    final payload = jsonEncode({
      'target_addrs': targetAddrs,
      if (qrUri != null) 'qr_uri': qrUri,
    });
    final cstr = payload.toNativeUtf8();
    try {
      final res = _invokeJson(() => _pairPeer(cstr));
      return (res as num).toInt();
    } finally {
      calloc.free(cstr);
    }
  }

  /// Toggles Rust-side unredacted logging mode (§9.5, #37).
  void setUnredactedLogging(bool enabled) {
    _invokeJson(() => _setUnredactedLogging(enabled));
  }

  /// Appends a sanitized Flutter-side diagnostic line into the engine buffer & rolling log (#37).
  void appendLog({
    required String level,
    required String message,
    int? session,
    String? detail,
  }) {
    final payload = jsonEncode({
      'level': level,
      'message': message,
      if (session != null) 'session': session,
      if (detail != null) 'detail': detail,
    });
    final cstr = payload.toNativeUtf8();
    try {
      _invokeJson(() => _appendLog(cstr));
    } finally {
      calloc.free(cstr);
    }
  }

  /// Reports OS thermal pressure (`0=none, 1=light, 2=moderate, 3=severe/critical`) to Rust (#41e / A8).
  void setThermalState(int level) {
    final fn = _setThermalState;
    if (fn != null) {
      fn(level.clamp(0, 3));
    }
  }

  /// Returns `true` when `libpeerbolt_ffi` was built with `--features disable-telemetry` (#39).
  bool isTelemetryCompiledOut() => _isTelemetryCompiledOut();

  /// Verifies a domain-separated Ed25519 signature over an `updates.json` payload (Phase 8 Step B1).
  bool verifyManifestEd25519({
    required String pubkeyHex,
    required String payloadUtf8,
    required String sigB64,
  }) {
    final fn = _verifyManifestEd25519;
    if (fn == null) return false;
    final pkPtr = pubkeyHex.toNativeUtf8();
    final payloadPtr = payloadUtf8.toNativeUtf8();
    final sigPtr = sigB64.toNativeUtf8();
    try {
      return fn(pkPtr, payloadPtr, sigPtr);
    } finally {
      calloc.free(pkPtr);
      calloc.free(payloadPtr);
      calloc.free(sigPtr);
    }
  }
}

