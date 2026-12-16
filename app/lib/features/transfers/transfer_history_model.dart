// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import '../../core/speed_timeline.dart';

/// Persisted transfer history record and formatting helpers.
enum TransferDirection { sent, received }

enum TransferStatus { completed, paused, cancelled, failed }

/// Snapshot of an active physical transport path recorded during a session.
class TransferPathSnapshot {
  final String linkClass;
  final int connections;
  final int rttMs;
  final int speedBps;

  const TransferPathSnapshot({
    required this.linkClass,
    required this.connections,
    required this.rttMs,
    required this.speedBps,
  });

  Map<String, dynamic> toJson() => {
        'linkClass': linkClass,
        'connections': connections,
        'rttMs': rttMs,
        'speedBps': speedBps,
      };

  factory TransferPathSnapshot.fromJson(Map<String, dynamic> json) {
    return TransferPathSnapshot(
      linkClass: (json['linkClass'] as String?) ?? 'Unknown',
      connections: (json['connections'] as num?)?.toInt() ?? 1,
      rttMs: (json['rttMs'] as num?)?.toInt() ?? 0,
      speedBps: (json['speedBps'] as num?)?.toInt() ?? 0,
    );
  }
}

class TransferRecord {
  final String id;
  final int session;
  final TransferDirection direction;
  final TransferStatus status;
  final String peerName;
  final List<String> fileNames;
  final int fileCount;
  final int bytesTransferred;
  final int totalBytes;
  final int durationMs;
  final double avgSpeedMBps;
  final double peakSpeedMBps;
  final int? transferDurationMs;
  final double? transferSpeedMBps;
  final int? finalizeDurationMs;
  final String? destDir;
  final DateTime timestamp;

  // Extended telemetry & transfer metadata
  final String? transferMethod;
  final String? transportMedium;
  final String? discoveredMedium;
  final int? connectionCount;
  final int? rttMs;
  final List<TransferPathSnapshot> paths;
  final String? collisionPolicy;
  final String? peerDeviceClass;
  final String? peerDeviceOs;
  final String? peerOsVersion;
  final String? peerAppVersion;
  final String? peerIdShort;
  final String? localPlatform;
  final String? localOsVersion;
  final String? localAppVersion;
  final String? cipherSuite;
  final String? cryptoResolver;
  final bool? zstdUsed;
  final int? wireBytes;
  final int? streamsPeak;
  final int? hashRetries;
  final int? resumedBytes;
  final int? filesCompleted;
  final int? filesTotal;
  final int skippedSymlinks;
  final bool? hasExecutables;
  final Map<String, dynamic>? stageAttribution;
  final Map<String, dynamic>? tcpStats;
  final List<SpeedTimelineSample> speedTimeline;
  final Map<String, dynamic>? wifiTelemetry;
  final String? errorCode;
  final int? wireErrorCode;
  final String? errorDetail;

  const TransferRecord({
    required this.id,
    required this.session,
    required this.direction,
    required this.status,
    required this.peerName,
    required this.fileNames,
    required this.fileCount,
    required this.bytesTransferred,
    required this.totalBytes,
    required this.durationMs,
    required this.avgSpeedMBps,
    required this.peakSpeedMBps,
    this.transferDurationMs,
    this.transferSpeedMBps,
    this.finalizeDurationMs,
    this.destDir,
    required this.timestamp,
    this.transferMethod,
    this.transportMedium,
    this.discoveredMedium,
    this.connectionCount,
    this.rttMs,
    this.paths = const <TransferPathSnapshot>[],
    this.collisionPolicy,
    this.peerDeviceClass,
    this.peerDeviceOs,
    this.peerOsVersion,
    this.peerAppVersion,
    this.peerIdShort,
    this.localPlatform,
    this.localOsVersion,
    this.localAppVersion,
    this.cipherSuite,
    this.cryptoResolver,
    this.zstdUsed,
    this.wireBytes,
    this.streamsPeak,
    this.hashRetries,
    this.resumedBytes,
    this.filesCompleted,
    this.filesTotal,
    this.skippedSymlinks = 0,
    this.hasExecutables,
    this.stageAttribution,
    this.tcpStats,
    this.speedTimeline = const <SpeedTimelineSample>[],
    this.wifiTelemetry,
    this.errorCode,
    this.wireErrorCode,
    this.errorDetail,
  });

  /// True when at least one segment was restored from an existing `.part` file on resume.
  bool get wasResumed => (resumedBytes ?? 0) > 0;

  String get primaryLabel {
    final effectiveCount = (filesTotal != null && filesTotal! > fileCount)
        ? filesTotal!
        : fileCount;
    if (fileNames.isEmpty) {
      return effectiveCount == 1 ? '1 file' : '$effectiveCount files';
    }
    if (fileNames.length == 1 && effectiveCount <= 1) {
      return fileNames.first;
    }
    final remaining =
        (effectiveCount > fileNames.length ? effectiveCount : fileNames.length) - 1;
    return '${fileNames.first} + $remaining more';
  }

  /// Compact one-line summary of method, transport, and policy for list tiles.
  String get metadataSummary {
    final parts = <String>[];
    if (transferMethod != null && transferMethod!.isNotEmpty) {
      parts.add(transferMethod!);
    }
    final medium = discoveredMedium ?? transportMedium;
    if (medium != null && medium.isNotEmpty) {
      parts.add(medium);
    }
    if (connectionCount != null && connectionCount! > 0) {
      parts.add('$connectionCount conn${connectionCount == 1 ? '' : 's'}');
    }
    if (collisionPolicy != null && collisionPolicy!.isNotEmpty) {
      parts.add(formatCollisionPolicyLabel(collisionPolicy!));
    }
    return parts.join(' · ');
  }

  Map<String, dynamic> toJson() => {
        'id': id,
        'session': session,
        'direction': direction.name,
        'status': status.name,
        'peerName': peerName,
        'fileNames': fileNames,
        'fileCount': fileCount,
        'filesCompleted': filesCompleted ?? fileCount,
        'filesTotal': filesTotal ?? fileCount,
        if (skippedSymlinks > 0) 'skippedSymlinks': skippedSymlinks,
        'bytesTransferred': bytesTransferred,
        'totalBytes': totalBytes,
        'durationMs': durationMs,
        'avgSpeedMBps': double.parse(avgSpeedMBps.toStringAsFixed(3)),
        'peakSpeedMBps': double.parse(peakSpeedMBps.toStringAsFixed(3)),
        if (transferDurationMs != null) 'transferDurationMs': transferDurationMs,
        if (transferSpeedMBps != null)
          'transferSpeedMBps': double.parse(transferSpeedMBps!.toStringAsFixed(3)),
        if (finalizeDurationMs != null) 'finalizeDurationMs': finalizeDurationMs,
        'destDir': destDir,
        'timestamp': timestamp.toIso8601String(),
        if (transferMethod != null) 'transferMethod': transferMethod,
        if (transportMedium != null) 'transportMedium': transportMedium,
        if (discoveredMedium != null) 'discoveredMedium': discoveredMedium,
        if (connectionCount != null) 'connectionCount': connectionCount,
        if (rttMs != null) 'rttMs': rttMs,
        if (paths.isNotEmpty) 'paths': paths.map((p) => p.toJson()).toList(),
        if (collisionPolicy != null) 'collisionPolicy': collisionPolicy,
        if (peerDeviceClass != null) 'peerDeviceClass': peerDeviceClass,
        if (peerDeviceOs != null) 'peerDeviceOS': peerDeviceOs,
        if (peerOsVersion != null) 'peerOsVersion': peerOsVersion,
        if (peerAppVersion != null) 'peerAppVersion': peerAppVersion,
        if (peerIdShort != null) 'peerIdShort': peerIdShort,
        if (localPlatform != null) 'localPlatform': localPlatform,
        if (localOsVersion != null) 'localOsVersion': localOsVersion,
        if (localAppVersion != null) 'localAppVersion': localAppVersion,
        if (cipherSuite != null) 'cipherSuite': cipherSuite,
        if (cryptoResolver != null) 'cryptoResolver': cryptoResolver,
        if (zstdUsed != null) 'zstdUsed': zstdUsed,
        if (wireBytes != null) 'wireBytes': wireBytes,
        if (streamsPeak != null) 'streamsPeak': streamsPeak,
        if (hashRetries != null) 'hashRetries': hashRetries,
        if (resumedBytes != null) 'resumedBytes': resumedBytes,
        if (wasResumed) 'wasResumed': true,
        if (hasExecutables != null) 'hasExecutables': hasExecutables,
        if (stageAttribution != null) 'stageAttribution': stageAttribution,
        if (tcpStats != null) 'tcpStats': tcpStats,
        if (speedTimeline.isNotEmpty) 'speedTimeline': encodeSpeedTimeline(speedTimeline),
        if (wifiTelemetry != null) 'wifiTelemetry': wifiTelemetry,
        if (errorCode != null) 'errorCode': errorCode,
        if (wireErrorCode != null) 'wireErrorCode': wireErrorCode,
        if (errorDetail != null) 'errorDetail': errorDetail,
      };

  /// Privacy-safe export representation: strips peer names, IPs, filenames, and local paths
  /// while retaining full transfer telemetry, link stats, extension breakdown, and error codes.
  Map<String, dynamic> toAnonymizedJson() {
    final peerToken = (peerIdShort != null && peerIdShort!.isNotEmpty)
        ? 'peer_${peerIdShort!.toLowerCase()}'
        : 'peer_${_fnv1aShort(peerName)}';

    final extCounts = <String, int>{};
    final validExt = RegExp(r'^\.[a-z0-9]{1,10}$');
    for (final name in fileNames) {
      final dot = name.lastIndexOf('.');
      final candidate = (dot > 0 && dot < name.length - 1)
          ? name.substring(dot).toLowerCase()
          : '';
      final ext = validExt.hasMatch(candidate) ? candidate : '(no_ext_or_folder)';
      extCounts[ext] = (extCounts[ext] ?? 0) + 1;
    }

    return {
      'id': id,
      'session': session,
      'direction': direction.name,
      'status': status.name,
      'peerAnonId': peerToken,
      if (peerDeviceClass != null) 'peerDeviceClass': peerDeviceClass,
      if (peerDeviceOs != null) 'peerDeviceOS': peerDeviceOs,
      if (peerOsVersion != null) 'peerOsBucket': coarseOsBucket(peerOsVersion!),
      if (peerAppVersion != null) 'peerAppVersion': peerAppVersion,
      if (localPlatform != null) 'localPlatform': localPlatform,
      if (localOsVersion != null) 'localOsBucket': coarseOsBucket(localOsVersion!),
      if (localAppVersion != null) 'localAppVersion': localAppVersion,
      if (cipherSuite != null) 'cipherSuite': cipherSuite,
      if (cryptoResolver != null) 'cryptoResolver': cryptoResolver,
      if (zstdUsed != null) 'zstdUsed': zstdUsed,
      if (wireBytes != null) 'wireBytes': wireBytes,
      if (streamsPeak != null) 'streamsPeak': streamsPeak,
      if (hashRetries != null) 'hashRetries': hashRetries,
      if (resumedBytes != null) 'resumedBytes': resumedBytes,
      if (wasResumed) 'wasResumed': true,
      'transferMethod': transferMethod ?? 'Unknown',
      if (discoveredMedium != null) 'discoveredMedium': discoveredMedium,
      if (transportMedium != null) 'transportMedium': transportMedium,
      if (connectionCount != null) 'connectionCount': connectionCount,
      if (rttMs != null) 'rttMs': rttMs,
      if (paths.isNotEmpty) 'paths': paths.map((p) => p.toJson()).toList(),
      if (collisionPolicy != null) 'collisionPolicy': collisionPolicy,
      'fileCount': fileCount,
      'filesCompleted': filesCompleted ?? fileCount,
      'filesTotal': filesTotal ?? fileCount,
      if (extCounts.isNotEmpty) 'rootItemTypes': extCounts,
      if (skippedSymlinks > 0) 'skippedSymlinks': skippedSymlinks,
      if (hasExecutables != null) 'hasExecutables': hasExecutables,
      'bytesTransferred': bytesTransferred,
      'totalBytes': totalBytes,
      'completionRatio': totalBytes > 0
          ? double.parse((bytesTransferred / totalBytes).clamp(0.0, 1.0).toStringAsFixed(4))
          : 0.0,
      'durationMs': durationMs,
      'avgSpeedMBps': double.parse(avgSpeedMBps.toStringAsFixed(3)),
      'peakSpeedMBps': double.parse(peakSpeedMBps.toStringAsFixed(3)),
      if (transferDurationMs != null) 'transferDurationMs': transferDurationMs,
      if (transferSpeedMBps != null)
        'transferSpeedMBps': double.parse(transferSpeedMBps!.toStringAsFixed(3)),
      if (finalizeDurationMs != null) 'finalizeDurationMs': finalizeDurationMs,
      if (stageAttribution != null) 'stageAttribution': stageAttribution,
      if (tcpStats != null) 'tcpStats': tcpStats,
      if (speedTimeline.isNotEmpty) 'speedTimeline': encodeSpeedTimeline(speedTimeline),
      if (wifiTelemetry != null) 'wifiTelemetry': wifiTelemetry,
      if (errorCode != null) 'errorCode': errorCode,
      if (wireErrorCode != null) 'wireErrorCode': wireErrorCode,
      if (errorDetail != null) 'errorDetail': _redactSensitiveTokens(errorDetail!),
      'timestamp': timestamp.toIso8601String(),
    };
  }

  factory TransferRecord.fromJson(Map<String, dynamic> json) {
    final dirStr = (json['direction'] as String?) ?? 'received';
    final statusStr = (json['status'] as String?) ?? 'completed';
    final rawFiles = (json['fileNames'] as List?) ?? const [];
    final rawPaths = (json['paths'] as List?) ?? const [];
    return TransferRecord(
      id: (json['id'] as String?) ??
          '${json['timestamp'] ?? DateTime.now().millisecondsSinceEpoch}',
      session: (json['session'] as num?)?.toInt() ?? 0,
      direction: dirStr == 'sent' ? TransferDirection.sent : TransferDirection.received,
      status: TransferStatus.values.firstWhere(
        (s) => s.name == statusStr,
        orElse: () => TransferStatus.completed,
      ),
      peerName: (json['peerName'] as String?) ?? 'Unknown device',
      fileNames: rawFiles.map((e) => e.toString()).toList(),
      fileCount: (json['fileCount'] as num?)?.toInt() ?? rawFiles.length,
      bytesTransferred: (json['bytesTransferred'] as num?)?.toInt() ?? 0,
      totalBytes: (json['totalBytes'] as num?)?.toInt() ?? 0,
      durationMs: (json['durationMs'] as num?)?.toInt() ?? 0,
      avgSpeedMBps: (json['avgSpeedMBps'] as num?)?.toDouble() ?? 0.0,
      peakSpeedMBps: (json['peakSpeedMBps'] as num?)?.toDouble() ?? 0.0,
      transferDurationMs: (json['transferDurationMs'] as num?)?.toInt(),
      transferSpeedMBps: (json['transferSpeedMBps'] as num?)?.toDouble(),
      finalizeDurationMs: (json['finalizeDurationMs'] as num?)?.toInt(),
      destDir: json['destDir'] as String?,
      timestamp: DateTime.tryParse((json['timestamp'] as String?) ?? '') ?? DateTime.now(),
      transferMethod: json['transferMethod'] as String?,
      transportMedium: json['transportMedium'] as String?,
      discoveredMedium: json['discoveredMedium'] as String?,
      connectionCount: (json['connectionCount'] as num?)?.toInt(),
      rttMs: (json['rttMs'] as num?)?.toInt(),
      paths: [
        for (final item in rawPaths)
          if (item is Map)
            TransferPathSnapshot.fromJson(Map.from(item)),
      ],
      collisionPolicy: json['collisionPolicy'] as String?,
      peerDeviceClass: json['peerDeviceClass'] as String?,
      peerDeviceOs: (json['peerDeviceOS'] ?? json['peerDeviceOs']) as String?,
      peerOsVersion: json['peerOsVersion'] as String?,
      peerAppVersion: json['peerAppVersion'] as String?,
      peerIdShort: json['peerIdShort'] as String?,
      localPlatform: json['localPlatform'] as String?,
      localOsVersion: json['localOsVersion'] as String?,
      localAppVersion: json['localAppVersion'] as String?,
      cipherSuite: json['cipherSuite'] as String?,
      cryptoResolver: json['cryptoResolver'] as String?,
      zstdUsed: json['zstdUsed'] as bool?,
      wireBytes: (json['wireBytes'] as num?)?.toInt(),
      streamsPeak: (json['streamsPeak'] as num?)?.toInt(),
      hashRetries: (json['hashRetries'] as num?)?.toInt(),
      resumedBytes: (json['resumedBytes'] as num?)?.toInt(),
      filesCompleted: (json['filesCompleted'] as num?)?.toInt(),
      filesTotal: (json['filesTotal'] as num?)?.toInt(),
      skippedSymlinks: (json['skippedSymlinks'] as num?)?.toInt() ?? 0,
      hasExecutables: json['hasExecutables'] as bool?,
      stageAttribution: json['stageAttribution'] is Map
          ? Map<String, dynamic>.from(json['stageAttribution'] as Map)
          : null,
      tcpStats: json['tcpStats'] is Map
          ? Map<String, dynamic>.from(json['tcpStats'] as Map)
          : null,
      speedTimeline: decodeSpeedTimeline(json['speedTimeline']),
      wifiTelemetry: json['wifiTelemetry'] is Map
          ? Map<String, dynamic>.from(json['wifiTelemetry'] as Map)
          : null,
      errorCode: json['errorCode'] as String?,
      wireErrorCode: (json['wireErrorCode'] as num?)?.toInt(),
      errorDetail: json['errorDetail'] as String?,
    );
  }
}

/// Serializes selected transfer records into a structured JSON envelope.
String exportHistoryRecordsJson(
  List<TransferRecord> records, {
  bool anonymized = true,
}) {
  final payload = {
    'schema_version': 1,
    'exported_at': DateTime.now().toIso8601String(),
    'anonymized': anonymized,
    'record_count': records.length,
    'records': records
        .map((r) => anonymized ? r.toAnonymizedJson() : r.toJson())
        .toList(),
  };
  return const JsonEncoder.withIndent('  ').convert(payload);
}

String _fnv1aShort(String input) {
  var hash = 0x811c9dc5;
  for (final codeUnit in input.codeUnits) {
    hash ^= codeUnit;
    hash = (hash * 0x01000193) & 0xffffffff;
  }
  return hash.toRadixString(16).padLeft(8, '0').substring(0, 8);
}

/// Normalizes a coarse OS version into a privacy-safe anonymized bucket (e.g. "ubuntu-26.04",
/// "android-13", "windows-11", "macos-15") while stripping build or kernel suffixes.
String coarseOsBucket(String raw) {
  final trimmed = raw.trim().toLowerCase();
  if (trimmed.isEmpty) return 'unknown';
  final match = RegExp(r'^([a-z]+)(?:\s+(\d+(?:\.\d+)?))?').firstMatch(trimmed);
  if (match == null) return 'unknown';
  final family = match.group(1)!;
  final ver = match.group(2);
  return (ver != null && ver.isNotEmpty) ? '$family-$ver' : family;
}

String _redactSensitiveTokens(String input) {
  var out = input.replaceAll(
    RegExp(r'\b(?:\d{1,3}\.){3}\d{1,3}(?::\d+)?\b'),
    '<ip>',
  );
  out = out.replaceAll(
    RegExp(r'(?:/home/|/Users/|C:\\Users\\)[^\s/\\]+'),
    '<home>',
  );
  return out;
}

String formatCollisionPolicyLabel(String raw) {
  switch (raw.toLowerCase()) {
    case 'autorename':
    case 'auto_rename':
      return 'Auto-Rename';
    case 'overwrite':
      return 'Overwrite';
    case 'skip':
      return 'Skip';
    default:
      return raw;
  }
}

String formatTransferBytes(int bytes) {
  if (bytes <= 0) return '0 B';
  if (bytes < 1024) return '$bytes B';
  if (bytes < 1024 * 1024) return '${(bytes / 1024).toStringAsFixed(1)} KB';
  if (bytes < 1024 * 1024 * 1024) {
    return '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB';
  }
  return '${(bytes / (1024 * 1024 * 1024)).toStringAsFixed(2)} GB';
}

String formatDurationMs(int ms) {
  if (ms <= 0) return '<1s';
  if (ms < 1000) return '${ms}ms';
  final totalSecs = ms ~/ 1000;
  final hours = totalSecs ~/ 3600;
  final mins = (totalSecs % 3600) ~/ 60;
  final secs = totalSecs % 60;
  if (hours > 0) return '${hours}h ${mins}m ${secs}s';
  if (mins > 0) return '${mins}m ${secs}s';
  return '${(ms / 1000.0).toStringAsFixed(1)}s';
}

String formatRelativeTime(DateTime dt) {
  final diff = DateTime.now().difference(dt);
  if (diff.inSeconds < 60) return 'Just now';
  if (diff.inMinutes < 60) return '${diff.inMinutes}m ago';
  if (diff.inHours < 24) return '${diff.inHours}h ago';
  if (diff.inDays < 7) return '${diff.inDays}d ago';
  final m = dt.month.toString().padLeft(2, '0');
  final d = dt.day.toString().padLeft(2, '0');
  return '${dt.year}-$m-$d';
}
