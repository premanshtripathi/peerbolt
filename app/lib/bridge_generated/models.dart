// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

/// Localization translation / wire error transfer object (§9.3, §10.4).
class FfiCoreError {
  final String code;
  final int? wireCode;
  final bool retryable;
  final String messageKey;
  final String? detail;

  const FfiCoreError({
    required this.code,
    this.wireCode,
    required this.retryable,
    required this.messageKey,
    this.detail,
  });

  factory FfiCoreError.fromJson(Map<String, dynamic> json) {
    return FfiCoreError(
      code: json['code'] as String? ?? 'UNKNOWN',
      wireCode: json['wire_code'] as int?,
      retryable: json['retryable'] as bool? ?? false,
      messageKey: json['message_key'] as String? ?? 'error.unknown',
      detail: json['detail'] as String?,
    );
  }

  Map<String, dynamic> toJson() => {
    'code': code,
    if (wireCode != null) 'wire_code': wireCode,
    'retryable': retryable,
    'message_key': messageKey,
    if (detail != null) 'detail': detail,
  };

  @override
  String toString() => 'FfiCoreError($code: ${detail ?? messageKey})';
}

/// Node visibility modes (§9.1, §10.2).
enum FfiVisibilityMode {
  everyone,
  contacts,
  hidden;

  static FfiVisibilityMode fromJson(dynamic json) {
    if (json is int) {
      switch (json) {
        case 0:
          return FfiVisibilityMode.everyone;
        case 1:
          return FfiVisibilityMode.contacts;
        case 2:
          return FfiVisibilityMode.hidden;
        default:
          return FfiVisibilityMode.contacts;
      }
    }
    final s = json.toString().toLowerCase();
    switch (s) {
      case 'everyone':
        return FfiVisibilityMode.everyone;
      case 'contacts':
        return FfiVisibilityMode.contacts;
      case 'hidden':
        return FfiVisibilityMode.hidden;
      default:
        return FfiVisibilityMode.contacts;
    }
  }

  String toJson() {
    switch (this) {
      case FfiVisibilityMode.everyone:
        return 'Everyone';
      case FfiVisibilityMode.contacts:
        return 'Contacts';
      case FfiVisibilityMode.hidden:
        return 'Hidden';
    }
  }
}

/// Link classification rank (§4.4, §9.2).
enum FfiLinkClass {
  thunderboltOrUsb4,
  wiredEthernet2_5GPlus,
  wiredEthernet1G,
  usbTether,
  wifiDirectOrP2p,
  wifi5or6GHz,
  wifi2_4GHzOrFastEthernet;

  static FfiLinkClass fromJson(dynamic json) {
    if (json is int) {
      switch (json) {
        case 1:
          return FfiLinkClass.thunderboltOrUsb4;
        case 2:
          return FfiLinkClass.wiredEthernet2_5GPlus;
        case 3:
          return FfiLinkClass.wiredEthernet1G;
        case 4:
          return FfiLinkClass.usbTether;
        case 5:
          return FfiLinkClass.wifiDirectOrP2p;
        case 6:
          return FfiLinkClass.wifi5or6GHz;
        case 7:
        default:
          return FfiLinkClass.wifi2_4GHzOrFastEthernet;
      }
    }
    final s = json.toString().toLowerCase();
    if (s.contains('thunderbolt') || s.contains('usb4')) {
      return FfiLinkClass.thunderboltOrUsb4;
    } else if (s.contains('2_5g') || s.contains('2.5g')) {
      return FfiLinkClass.wiredEthernet2_5GPlus;
    } else if (s.contains('1g') || s.contains('gigabit')) {
      return FfiLinkClass.wiredEthernet1G;
    } else if (s.contains('2_4ghz') || s.contains('2.4ghz') || s.contains('fastethernet')) {
      return FfiLinkClass.wifi2_4GHzOrFastEthernet;
    } else if (s.contains('usbtether') || s.contains('usb_tether') || s.contains('tether')) {
      return FfiLinkClass.usbTether;
    } else if (s.contains('direct') || s.contains('p2p') || s.contains('awdl')) {
      return FfiLinkClass.wifiDirectOrP2p;
    } else if (s.contains('5ghz') || s.contains('6ghz') || s.contains('5or6')) {
      return FfiLinkClass.wifi5or6GHz;
    } else {
      return FfiLinkClass.wifi2_4GHzOrFastEthernet;
    }
  }

  String get displayName {
    switch (this) {
      case FfiLinkClass.thunderboltOrUsb4:
        return 'Thunderbolt / USB4';
      case FfiLinkClass.wiredEthernet2_5GPlus:
        return 'Ethernet 2.5G+';
      case FfiLinkClass.wiredEthernet1G:
        return 'Ethernet 1G';
      case FfiLinkClass.usbTether:
        return 'USB Tether';
      case FfiLinkClass.wifiDirectOrP2p:
        return 'Hotspot / Wi-Fi P2P';
      case FfiLinkClass.wifi5or6GHz:
        return 'Wi-Fi 5/6 GHz';
      case FfiLinkClass.wifi2_4GHzOrFastEthernet:
        return 'Wi-Fi 2.4 GHz';
    }
  }
}

/// Statistics for an active multiplexed physical path (§9.2).
class FfiPathStat {
  final FfiLinkClass class_;
  final int speedBps;
  final int rttMs;
  final int connections;

  const FfiPathStat({
    required this.class_,
    required this.speedBps,
    required this.rttMs,
    required this.connections,
  });

  factory FfiPathStat.fromJson(Map<String, dynamic> json) {
    return FfiPathStat(
      class_: FfiLinkClass.fromJson(json['class']),
      speedBps: (json['speed_bps'] as num?)?.toInt() ?? 0,
      rttMs: (json['rtt_ms'] as num?)?.toInt() ?? 0,
      connections: (json['connections'] as num?)?.toInt() ?? 1,
    );
  }

  Map<String, dynamic> toJson() => {
    'class': class_.name,
    'speed_bps': speedBps,
    'rtt_ms': rttMs,
    'connections': connections,
  };
}

/// Transfer session state machine states (§9.1, §9.2).
enum FfiSessionState {
  connecting,
  handshaking,
  waitingForSas,
  waitingForAccept,
  manifest,
  streaming,
  verifying,
  paused,
  reconnecting,
  completed,
  cancelled,
  failed;

  static FfiSessionState fromJson(dynamic json) {
    final s = json.toString().toLowerCase();
    switch (s) {
      case 'connecting':
        return FfiSessionState.connecting;
      case 'handshaking':
        return FfiSessionState.handshaking;
      case 'waitingforsas':
      case 'waiting_for_sas':
        return FfiSessionState.waitingForSas;
      case 'waitingforaccept':
      case 'waiting_for_accept':
        return FfiSessionState.waitingForAccept;
      case 'manifest':
        return FfiSessionState.manifest;
      case 'streaming':
        return FfiSessionState.streaming;
      case 'verifying':
        return FfiSessionState.verifying;
      case 'paused':
        return FfiSessionState.paused;
      case 'reconnecting':
        return FfiSessionState.reconnecting;
      case 'completed':
        return FfiSessionState.completed;
      case 'cancelled':
        return FfiSessionState.cancelled;
      case 'failed':
      default:
        return FfiSessionState.failed;
    }
  }
}

/// 10 Hz Numeric Progress Snapshot (§9.2).
class FfiProgressTick {
  final int session;
  final FfiSessionState state;
  final int bytesDone;
  final int bytesTotal;
  final bool totalIsFinal;
  final int filesDone;
  final int filesTotal;
  final int speedBps;
  final int? etaSeconds;
  final List<FfiPathStat> paths;

  const FfiProgressTick({
    required this.session,
    required this.state,
    required this.bytesDone,
    required this.bytesTotal,
    required this.totalIsFinal,
    required this.filesDone,
    required this.filesTotal,
    required this.speedBps,
    this.etaSeconds,
    required this.paths,
  });

  factory FfiProgressTick.fromJson(Map<String, dynamic> json) {
    return FfiProgressTick(
      session: (json['session'] as num?)?.toInt() ?? 0,
      state: FfiSessionState.fromJson(json['state']),
      bytesDone: (json['bytes_done'] as num?)?.toInt() ?? 0,
      bytesTotal: (json['bytes_total'] as num?)?.toInt() ?? 0,
      totalIsFinal: json['total_is_final'] as bool? ?? true,
      filesDone: (json['files_done'] as num?)?.toInt() ?? 0,
      filesTotal: (json['files_total'] as num?)?.toInt() ?? 0,
      speedBps: (json['speed_bps'] as num?)?.toInt() ?? 0,
      etaSeconds: (json['eta_seconds'] as num?)?.toInt(),
      paths: (json['paths'] as List<dynamic>?)
              ?.map((p) => FfiPathStat.fromJson(p as Map<String, dynamic>))
              .toList() ??
          const [],
    );
  }

  double get fraction => bytesTotal > 0 ? (bytesDone / bytesTotal).clamp(0.0, 1.0) : 0.0;
  /// Instantaneous speed in decimal MB/s (`1 MB/s = 1,000,000 B/s`, #41b).
  double get speedMBps => speedBps / 8000000.0;

  /// Instantaneous speed in binary MiB/s (`1 MiB/s = 1,048,576 B/s`, #41b).
  double get speedMiBps => speedBps / (8.0 * 1024.0 * 1024.0);

  /// Instantaneous speed in megabits per second (`1 Mbps = 1,000,000 bit/s`, #41b).
  double get speedMbps => speedBps / 1000000.0;
}

/// Trust classification levels for remote devices (§5.6, §9.1).
enum FfiTrustLevel {
  unknown(0),
  verified(1),
  trusted(2),
  blocked(3);

  final int value;
  const FfiTrustLevel(this.value);

  static FfiTrustLevel fromJson(dynamic json) {
    if (json is int) {
      switch (json) {
        case 0:
          return FfiTrustLevel.unknown;
        case 1:
          return FfiTrustLevel.verified;
        case 2:
          return FfiTrustLevel.trusted;
        case 3:
          return FfiTrustLevel.blocked;
        default:
          return FfiTrustLevel.unknown;
      }
    }
    final s = json.toString().toLowerCase();
    switch (s) {
      case 'unknown':
        return FfiTrustLevel.unknown;
      case 'verified':
        return FfiTrustLevel.verified;
      case 'trusted':
        return FfiTrustLevel.trusted;
      case 'blocked':
        return FfiTrustLevel.blocked;
      default:
        return FfiTrustLevel.unknown;
    }
  }
}

/// Collision resolution policy for file naming conflicts (§6.8, §9.1).
enum FfiCollisionPolicy {
  autoRename(0),
  skip(1),
  overwrite(2);

  final int value;
  const FfiCollisionPolicy(this.value);

  static FfiCollisionPolicy fromJson(dynamic json) {
    if (json is int) {
      switch (json) {
        case 0:
          return FfiCollisionPolicy.autoRename;
        case 1:
          return FfiCollisionPolicy.skip;
        case 2:
          return FfiCollisionPolicy.overwrite;
      }
    }
    final s = json.toString().toLowerCase();
    switch (s) {
      case 'autorename':
      case 'auto_rename':
        return FfiCollisionPolicy.autoRename;
      case 'skip':
        return FfiCollisionPolicy.skip;
      case 'overwrite':
        return FfiCollisionPolicy.overwrite;
      default:
        return FfiCollisionPolicy.autoRename;
    }
  }

  String toJson() {
    switch (this) {
      case FfiCollisionPolicy.autoRename:
        return 'AutoRename';
      case FfiCollisionPolicy.skip:
        return 'Skip';
      case FfiCollisionPolicy.overwrite:
        return 'Overwrite';
    }
  }
}

/// Engine configuration DTO (§9.1).
class FfiEngineConfig {
  final int listenPort;
  final String deviceName;
  final String deviceClass;
  final String downloadDir;
  final String tempDir;
  final FfiVisibilityMode visibility;
  final FfiCollisionPolicy defaultCollisionPolicy;
  final String? identityKeyHex;
  final String? localOsVersion;
  final bool requireWrappedIdentity;

  const FfiEngineConfig({
    this.listenPort = 0,
    this.deviceName = 'PeerBolt Device',
    this.deviceClass = 'desktop',
    this.downloadDir = '',
    this.tempDir = '',
    this.visibility = FfiVisibilityMode.everyone,
    this.defaultCollisionPolicy = FfiCollisionPolicy.autoRename,
    this.identityKeyHex,
    this.localOsVersion,
    this.requireWrappedIdentity = false,
  });

  Map<String, dynamic> toJson() => {
    'listen_port': listenPort,
    'device_name': deviceName,
    'device_class': deviceClass,
    'download_dir': downloadDir,
    'temp_dir': tempDir,
    'visibility': visibility.toJson(),
    'default_collision_policy': defaultCollisionPolicy.toJson(),
    if (identityKeyHex != null && identityKeyHex!.isNotEmpty)
      'identity_key_hex': identityKeyHex,
    if (localOsVersion != null && localOsVersion!.isNotEmpty)
      'local_os_version': localOsVersion,
    if (requireWrappedIdentity) 'require_wrapped_identity': true,
  };

  factory FfiEngineConfig.fromJson(Map<String, dynamic> json) {
    return FfiEngineConfig(
      listenPort: (json['listen_port'] as num?)?.toInt() ?? 0,
      deviceName: json['device_name'] as String? ?? 'PeerBolt Device',
      deviceClass: json['device_class'] as String? ?? 'desktop',
      downloadDir: json['download_dir'] as String? ?? '',
      tempDir: json['temp_dir'] as String? ?? '',
      visibility: FfiVisibilityMode.fromJson(json['visibility']),
      defaultCollisionPolicy: FfiCollisionPolicy.fromJson(
        json['default_collision_policy'],
      ),
      localOsVersion: json['local_os_version'] as String?,
      requireWrappedIdentity: (json['require_wrapped_identity'] as bool?) ?? false,
    );
  }
}

/// Discovered peer candidate DTO (§9.1).
class FfiPeerInfo {
  final String peerIdHex;
  final String displayName;
  final String deviceClass;
  final String? deviceOs;
  final List<String> addresses;
  final FfiLinkClass linkClass;
  final int lastSeenEpochMs;
  final bool isTrusted;
  final String? trustedPeerIdHex;

  const FfiPeerInfo({
    required this.peerIdHex,
    required this.displayName,
    required this.deviceClass,
    this.deviceOs,
    required this.addresses,
    required this.linkClass,
    required this.lastSeenEpochMs,
    this.isTrusted = false,
    this.trustedPeerIdHex,
  });

  factory FfiPeerInfo.fromJson(Map<String, dynamic> json) {
    return FfiPeerInfo(
      peerIdHex: json['peer_id_hex'] as String? ?? '',
      displayName: json['display_name'] as String? ?? 'Unknown Peer',
      deviceClass: json['device_class'] as String? ?? 'desktop',
      deviceOs: json['device_os'] as String?,
      addresses: (json['addresses'] as List<dynamic>?)?.map((e) => e.toString()).toList() ?? const [],
      linkClass: FfiLinkClass.fromJson(json['best_link_class'] ?? json['link_class']),
      lastSeenEpochMs: (json['last_seen_epoch_ms'] as num?)?.toInt() ?? 0,
      isTrusted: json['is_trusted'] as bool? ?? false,
      trustedPeerIdHex: json['trusted_peer_id_hex'] as String?,
    );
  }
}

/// Low-frequency discrete engine events (§9.1).
abstract class FfiEngineEvent {
  const FfiEngineEvent();

  factory FfiEngineEvent.fromJson(Map<String, dynamic> json) {
    if (json.containsKey('PeerFound')) {
      return PeerFoundEvent(FfiPeerInfo.fromJson(json['PeerFound'] as Map<String, dynamic>));
    } else if (json.containsKey('PeerUpdated')) {
      return PeerUpdatedEvent(FfiPeerInfo.fromJson(json['PeerUpdated'] as Map<String, dynamic>));
    } else if (json.containsKey('PeerLost')) {
      final raw = json['PeerLost'];
      final id = raw is Map<String, dynamic>
          ? (raw['peer_id_hex'] as String? ?? '')
          : raw.toString();
      return PeerLostEvent(id);
    } else if (json.containsKey('IncomingOffer')) {
      final o = json['IncomingOffer'] as Map<String, dynamic>;
      final rawRoots = (o['root_names'] ?? o['roots']) as List<dynamic>?;
      return IncomingOfferEvent(
        session: (o['session'] as num).toInt(),
        peerId: (o['peer_id'] as String?) ?? '',
        senderName: (o['peer_name'] ?? o['sender_name']) as String? ?? 'Unknown',
        roots: rawRoots?.map((e) => e.toString()).toList() ?? const [],
        totalBytes: ((o['bytes_est'] ?? o['total_bytes']) as num?)?.toInt() ?? 0,
        totalFiles: ((o['files_est'] ?? o['total_files']) as num?)?.toInt() ?? 0,
        totalDirs: ((o['dirs_est'] ?? o['total_dirs']) as num?)?.toInt() ?? 0,
        isFinal: o['is_final'] as bool? ?? true,
        hasExecutables:
            (o['has_executables_hint'] ?? o['has_executables']) as bool? ?? false,
        isClipboard: o['is_clipboard'] as bool? ?? false,
      );
    } else if (json.containsKey('SasReady')) {
      final s = json['SasReady'] as Map<String, dynamic>;
      final rawWords = s['words'];
      final wordsList = rawWords is List
          ? rawWords.map((e) => e.toString()).toList()
          : rawWords is String
              ? rawWords.split(RegExp(r'\s+')).where((w) => w.isNotEmpty).toList()
              : const <String>[];
      return SasReadyEvent(
        session: (s['session'] as num).toInt(),
        peerId: s['peer_id'] as String? ?? '',
        peerName: s['peer_name'] as String? ?? 'Unknown Device',
        digits: s['digits'] as String? ?? '',
        words: wordsList,
        keyChanged:
            (s['key_changed_warning'] ?? s['key_changed']) as bool? ?? false,
      );
    } else if (json.containsKey('SessionState')) {
      final st = json['SessionState'] as Map<String, dynamic>;
      return SessionStateEvent(
        session: (st['session'] as num).toInt(),
        state: FfiSessionState.fromJson(st['state']),
        detail: st['detail'] as String?,
        peerDeviceClass: st['peer_device_class'] as String?,
        peerDeviceOs: st['peer_device_os'] as String?,
      );
    } else if (json.containsKey('PeerPaired')) {
      final p = json['PeerPaired'] as Map<String, dynamic>;
      return PeerPairedEvent(
        session: (p['session'] as num).toInt(),
        peerId: p['peer_id'] as String? ?? '',
        peerName: p['peer_name'] as String? ?? 'Paired Device',
        trustLevel: FfiTrustLevel.fromJson(p['trust_level']),
      );
    } else if (json.containsKey('SessionCompleted')) {
      final c = json['SessionCompleted'] as Map<String, dynamic>;
      return SessionCompletedEvent(
        session: (c['session'] as num).toInt(),
        success: c['success'] as bool? ?? true,
        bytesTransferred: ((c['bytes'] ?? c['bytes_transferred']) as num?)?.toInt() ?? 0,
        filesTransferred: ((c['files'] ?? c['files_transferred']) as num?)?.toInt() ?? 0,
        filesTotal: (c['files_total'] as num?)?.toInt(),
        bytesTotal: (c['bytes_total'] as num?)?.toInt(),
        skippedSymlinks: (c['skipped_symlinks'] as num?)?.toInt() ?? 0,
        durationMs: (c['duration_ms'] as num?)?.toInt() ?? 0,
        peerDeviceClass: c['peer_device_class'] as String?,
        peerDeviceOs: c['peer_device_os'] as String?,
        peerOsVersion: c['peer_os_version'] as String?,
        peerAppVersion: c['peer_app_version'] as String?,
        cipherSuite: c['cipher_suite'] as String?,
        cryptoResolver: c['crypto_resolver'] as String?,
        zstdUsed: c['zstd_used'] as bool?,
        wireBytes: (c['wire_bytes'] as num?)?.toInt(),
        streamsPeak: (c['streams_peak'] as num?)?.toInt(),
        hashRetries: (c['hash_retries'] as num?)?.toInt(),
        resumedBytes: (c['resumed_bytes'] as num?)?.toInt(),
        stageAttribution: c['stage_attribution'] is Map
            ? Map<String, dynamic>.from(c['stage_attribution'] as Map)
            : null,
        tcpStats: c['tcp_stats'] is Map
            ? Map<String, dynamic>.from(c['tcp_stats'] as Map)
            : null,
      );
    } else if (json.containsKey('Warning')) {
      final w = json['Warning'] as Map<String, dynamic>;
      return WarningEvent(
        session: (w['session'] as num?)?.toInt(),
        message: w['message'] as String? ?? '',
      );
    } else if (json.containsKey('Error')) {
      return ErrorEvent(FfiCoreError.fromJson(json['Error'] as Map<String, dynamic>));
    }
    return UnknownEngineEvent(json);
  }
}

class PeerFoundEvent extends FfiEngineEvent {
  final FfiPeerInfo peer;
  const PeerFoundEvent(this.peer);
}

class PeerUpdatedEvent extends FfiEngineEvent {
  final FfiPeerInfo peer;
  const PeerUpdatedEvent(this.peer);
}

class PeerLostEvent extends FfiEngineEvent {
  final String peerIdHex;
  const PeerLostEvent(this.peerIdHex);
}

class IncomingOfferEvent extends FfiEngineEvent {
  final int session;
  final String peerId;
  final String senderName;
  final List<String> roots;
  final int totalBytes;
  final int totalFiles;
  final int totalDirs;
  final bool isFinal;
  final bool hasExecutables;
  final bool isClipboard;

  bool get isFolderTransfer => totalDirs > 0;

  /// Stable key for session-scoped offer muting (#36b).
  String get muteKey {
    final pid = peerId.trim().toLowerCase();
    if (pid.isNotEmpty) return 'id:$pid';
    return 'name:${senderName.trim().toLowerCase()}';
  }

  const IncomingOfferEvent({
    required this.session,
    this.peerId = '',
    required this.senderName,
    required this.roots,
    required this.totalBytes,
    required this.totalFiles,
    this.totalDirs = 0,
    required this.isFinal,
    required this.hasExecutables,
    this.isClipboard = false,
  });
}

class SasReadyEvent extends FfiEngineEvent {
  final int session;
  final String peerId;
  final String peerName;
  final String digits;
  final List<String> words;
  final bool keyChanged;

  const SasReadyEvent({
    required this.session,
    this.peerId = '',
    this.peerName = 'Unknown Device',
    required this.digits,
    required this.words,
    required this.keyChanged,
  });
}

class SessionStateEvent extends FfiEngineEvent {
  final int session;
  final FfiSessionState state;
  final String? detail;
  final String? peerDeviceClass;
  final String? peerDeviceOs;

  const SessionStateEvent({
    required this.session,
    required this.state,
    this.detail,
    this.peerDeviceClass,
    this.peerDeviceOs,
  });
}

class SessionCompletedEvent extends FfiEngineEvent {
  final int session;
  final bool success;
  final int bytesTransferred;
  final int filesTransferred;
  final int? filesTotal;
  final int? bytesTotal;
  final int durationMs;
  final String? peerDeviceClass;
  final String? peerDeviceOs;
  final String? peerOsVersion;
  final String? peerAppVersion;
  final String? cipherSuite;
  final String? cryptoResolver;
  final bool? zstdUsed;
  final int? wireBytes;
  final int? streamsPeak;
  final int? hashRetries;
  final int? resumedBytes;
  final Map<String, dynamic>? stageAttribution;
  final Map<String, dynamic>? tcpStats;
  final int skippedSymlinks;

  const SessionCompletedEvent({
    required this.session,
    required this.success,
    required this.bytesTransferred,
    required this.filesTransferred,
    this.filesTotal,
    this.bytesTotal,
    this.skippedSymlinks = 0,
    required this.durationMs,
    this.peerDeviceClass,
    this.peerDeviceOs,
    this.peerOsVersion,
    this.peerAppVersion,
    this.cipherSuite,
    this.cryptoResolver,
    this.zstdUsed,
    this.wireBytes,
    this.streamsPeak,
    this.hashRetries,
    this.resumedBytes,
    this.stageAttribution,
    this.tcpStats,
  });
}

class WarningEvent extends FfiEngineEvent {
  final int? session;
  final String message;

  const WarningEvent({this.session, required this.message});
}

class ErrorEvent extends FfiEngineEvent {
  final FfiCoreError error;
  const ErrorEvent(this.error);
}

class UnknownEngineEvent extends FfiEngineEvent {
  final Map<String, dynamic> raw;
  const UnknownEngineEvent(this.raw);
}

/// Incomplete partial transfer DTO (§6.11, §9.1).
class FfiPartialTransfer {
  final String fileKeyHex;
  final String fileName;
  final String partPath;
  final int completedSegments;
  final int totalSegments;
  final int bytesTotal;

  const FfiPartialTransfer({
    required this.fileKeyHex,
    required this.fileName,
    required this.partPath,
    required this.completedSegments,
    required this.totalSegments,
    required this.bytesTotal,
  });

  factory FfiPartialTransfer.fromJson(Map<String, dynamic> json) {
    return FfiPartialTransfer(
      fileKeyHex: json['file_key_hex'] as String? ?? '',
      fileName: json['file_name'] as String? ?? '',
      partPath: json['part_path'] as String? ?? '',
      completedSegments: (json['completed_segments'] as num?)?.toInt() ?? 0,
      totalSegments: (json['total_segments'] as num?)?.toInt() ?? 0,
      bytesTotal: (json['bytes_total'] as num?)?.toInt() ?? 0,
    );
  }
}

/// Local physical network interface information (§4.1, §9.1).
class FfiInterfaceInfo {
  final String name;
  final String friendlyName;
  final FfiLinkClass linkClass;
  final int speedBps;
  final List<String> ipAddresses;
  final List<String> ipv4Cidrs;
  final bool isExcluded;

  const FfiInterfaceInfo({
    required this.name,
    required this.friendlyName,
    required this.linkClass,
    required this.speedBps,
    required this.ipAddresses,
    this.ipv4Cidrs = const [],
    required this.isExcluded,
  });

  factory FfiInterfaceInfo.fromJson(Map<String, dynamic> json) {
    return FfiInterfaceInfo(
      name: json['name'] as String? ?? '',
      friendlyName: json['friendly_name'] as String? ?? '',
      linkClass: FfiLinkClass.fromJson(json['link_class']),
      speedBps: (json['speed_bps'] as num?)?.toInt() ?? 0,
      ipAddresses: ((json['addrs'] ?? json['ip_addresses']) as List<dynamic>?)
              ?.map((e) => e.toString())
              .toList() ??
          const [],
      ipv4Cidrs: (json['ipv4_cidrs'] as List<dynamic>?)
              ?.map((e) => e.toString())
              .toList() ??
          const [],
      isExcluded: json.containsKey('is_up')
          ? !(json['is_up'] as bool? ?? true)
          : (json['is_excluded'] as bool? ?? false),
    );
  }
}

/// Structured QR pairing URI information (§5.5, §9.1).
class FfiQrInfo {
  final int version;
  final String? ssid;
  final String? psk;
  final String? sec;
  final String ip;
  final int port;
  final String peerIdHex;
  final String nonceHex;

  const FfiQrInfo({
    required this.version,
    this.ssid,
    this.psk,
    this.sec,
    required this.ip,
    required this.port,
    required this.peerIdHex,
    required this.nonceHex,
  });

  factory FfiQrInfo.fromJson(Map<String, dynamic> json) {
    return FfiQrInfo(
      version: (json['version'] as num?)?.toInt() ?? 1,
      ssid: json['ssid'] as String?,
      psk: json['psk'] as String?,
      sec: json['sec'] as String?,
      ip: json['ip'] as String? ?? '0.0.0.0',
      port: (json['port'] as num?)?.toInt() ?? 41330,
      peerIdHex: json['peer_id_hex'] as String? ?? '',
      nonceHex: json['nonce_hex'] as String? ?? '',
    );
  }
}

/// Persisted trusted peer record (§5.6, §9.1).
class FfiTrustedPeer {
  final String peerIdHex;
  final String displayName;
  final FfiTrustLevel trustLevel;
  final int lastSeenEpochMs;
  final bool autoAcceptFiles;
  final bool autoAcceptClipboard;
  final bool autoCopyClipboard;
  final int maxSessionBytes;

  const FfiTrustedPeer({
    required this.peerIdHex,
    required this.displayName,
    required this.trustLevel,
    required this.lastSeenEpochMs,
    this.autoAcceptFiles = false,
    this.autoAcceptClipboard = false,
    this.autoCopyClipboard = false,
    this.maxSessionBytes = 2 * 1024 * 1024 * 1024,
  });

  factory FfiTrustedPeer.fromJson(Map<String, dynamic> json) {
    final level = FfiTrustLevel.fromJson(json['trust_level']);
    return FfiTrustedPeer(
      peerIdHex: json['peer_id_hex'] as String? ?? '',
      displayName: json['display_name'] as String? ?? 'Peer',
      trustLevel: level,
      lastSeenEpochMs: (json['last_seen_epoch_ms'] as num?)?.toInt() ?? 0,
      autoAcceptFiles:
          json['auto_accept_files'] as bool? ?? (level == FfiTrustLevel.trusted),
      autoAcceptClipboard: json['auto_accept_clipboard'] as bool? ?? false,
      autoCopyClipboard: json['auto_copy_clipboard'] as bool? ?? false,
      maxSessionBytes:
          (json['max_session_bytes'] as num?)?.toInt() ?? (2 * 1024 * 1024 * 1024),
    );
  }
}

/// Result of binding the loopback bridge endpoint (§8.1).
class LoopbackBindResult {
  final int port;
  final String authTokenHex;

  const LoopbackBindResult({
    required this.port,
    required this.authTokenHex,
  });

  factory LoopbackBindResult.fromJson(Map<String, dynamic> json) {
    return LoopbackBindResult(
      port: (json['port'] as num).toInt(),
      authTokenHex: json['auth_token_hex'] as String,
    );
  }
}


/// Emitted when zero-file mutual SAS pairing completes and promotes both peers to Trusted.
class PeerPairedEvent extends FfiEngineEvent {
  final int session;
  final String peerId;
  final String peerName;
  final FfiTrustLevel trustLevel;

  const PeerPairedEvent({
    required this.session,
    required this.peerId,
    required this.peerName,
    required this.trustLevel,
  });
}

/// Lightweight TCP + Hello reachability probe result.
class FfiPeerProbeResult {
  final String resolvedAddr;
  final int rttMs;
  final String peerIdHex;
  final String? displayName;
  final String deviceClass;
  final String? deviceOs;
  final String? osVersion;
  final String appVersion;
  final FfiTrustLevel trustLevel;
  final bool visibilityRestricted;

  const FfiPeerProbeResult({
    required this.resolvedAddr,
    required this.rttMs,
    required this.peerIdHex,
    this.displayName,
    required this.deviceClass,
    this.deviceOs,
    this.osVersion,
    required this.appVersion,
    required this.trustLevel,
    required this.visibilityRestricted,
  });

  factory FfiPeerProbeResult.fromJson(Map<String, dynamic> json) {
    return FfiPeerProbeResult(
      resolvedAddr: json['resolved_addr'] as String? ?? '',
      rttMs: (json['rtt_ms'] as num?)?.toInt() ?? 0,
      peerIdHex: json['peer_id_hex'] as String? ?? '',
      displayName: json['display_name'] as String?,
      deviceClass: json['device_class'] as String? ?? 'desktop',
      deviceOs: json['device_os'] as String?,
      osVersion: json['os_version'] as String?,
      appVersion: json['app_version'] as String? ?? '',
      trustLevel: FfiTrustLevel.fromJson(json['trust_level']),
      visibilityRestricted: json['visibility_restricted'] as bool? ?? false,
    );
  }
}


/// Result of an authenticated, memory-only link speed test (#41c / B10).
class FfiLinkSpeedTestResult {
  final String resolvedAddr;
  final String? peerName;
  final String cipherSuite;
  final int rttMs;
  final int bytesTransferred;
  final int durationMs;
  final int throughputBps;
  final int? kernelRttUs;
  final int? tcpRetransmits;
  final int? sndCwnd;
  final int? deliveryRateBps;

  const FfiLinkSpeedTestResult({
    required this.resolvedAddr,
    this.peerName,
    required this.cipherSuite,
    required this.rttMs,
    required this.bytesTransferred,
    required this.durationMs,
    required this.throughputBps,
    this.kernelRttUs,
    this.tcpRetransmits,
    this.sndCwnd,
    this.deliveryRateBps,
  });

  /// Canonical decimal MB/s (`1 MB/s = 1,000,000 B/s = 8,000,000 bit/s`).
  double get throughputMBps => throughputBps / 8000000.0;

  factory FfiLinkSpeedTestResult.fromJson(Map<String, dynamic> json) {
    return FfiLinkSpeedTestResult(
      resolvedAddr: json['resolved_addr'] as String? ?? '',
      peerName: json['peer_name'] as String?,
      cipherSuite: json['cipher_suite'] as String? ?? 'Unknown',
      rttMs: (json['rtt_ms'] as num?)?.toInt() ?? 0,
      bytesTransferred: (json['bytes_transferred'] as num?)?.toInt() ?? 0,
      durationMs: (json['duration_ms'] as num?)?.toInt() ?? 0,
      throughputBps: (json['throughput_bps'] as num?)?.toInt() ?? 0,
      kernelRttUs: (json['kernel_rtt_us'] as num?)?.toInt(),
      tcpRetransmits: (json['tcp_retransmits'] as num?)?.toInt(),
      sndCwnd: (json['snd_cwnd'] as num?)?.toInt(),
      deliveryRateBps: (json['delivery_rate_bps'] as num?)?.toInt(),
    );
  }
}
