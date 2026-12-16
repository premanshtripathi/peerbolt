// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:typed_data';
import 'speed_units.dart';

/// Reference to a seekable Android `content://` descriptor held natively by token
/// so zero bytes are copied into app cache before transfer.
class StagedFdRef {
  final String token;
  final String name;
  final int size;
  final int mtimeNs;

  const StagedFdRef({
    required this.token,
    required this.name,
    this.size = 0,
    this.mtimeNs = 0,
  });

  static StagedFdRef? fromChannelMap(Map<dynamic, dynamic>? raw) {
    if (raw == null) return null;
    final token = raw['token']?.toString().trim() ?? '';
    final name = raw['name']?.toString().trim() ?? '';
    if (token.isEmpty || name.isEmpty) return null;
    return StagedFdRef(
      token: token,
      name: name,
      size: (raw['size'] as num?)?.toInt() ?? 0,
      mtimeNs: (raw['mtimeNs'] as num?)?.toInt() ?? 0,
    );
  }
}

/// Detached Unix/Android file descriptor ready to be handed directly to Rust `pb_ffi_send_to_peer`.
class FfiFdSourceItem {
  final int fd;
  final String name;
  final int size;
  final int mtimeNs;

  const FfiFdSourceItem({
    required this.fd,
    required this.name,
    this.size = 0,
    this.mtimeNs = 0,
  });

  Map<String, dynamic> toJson() => {
        'fd': fd,
        'name': name,
        'size': size,
        'mtime_ns': mtimeNs,
      };

  static FfiFdSourceItem? fromChannelMap(Map<dynamic, dynamic>? raw) {
    if (raw == null) return null;
    final fd = (raw['fd'] as num?)?.toInt() ?? -1;
    final name = raw['name']?.toString().trim() ?? '';
    if (fd < 0 || name.isEmpty) return null;
    return FfiFdSourceItem(
      fd: fd,
      name: name,
      size: (raw['size'] as num?)?.toInt() ?? 0,
      mtimeNs: (raw['mtime_ns'] as num?)?.toInt() ??
          (raw['mtimeNs'] as num?)?.toInt() ??
          0,
    );
  }
}

/// In-memory payload (e.g., clipboard screenshot or Quick Text) sent directly from RAM with zero disk writes.
class MemoryBlobItem {
  final String name;
  final Uint8List bytes;
  final int mtimeNs;

  const MemoryBlobItem({
    required this.name,
    required this.bytes,
    this.mtimeNs = 0,
  });
}

/// Result returned by Android zero-copy file picker (`pickFilesZeroCopyRich`).
class PickedZeroCopyFiles {
  final List<String> paths;
  final List<StagedFdRef> fdRefs;

  const PickedZeroCopyFiles({
    this.paths = const [],
    this.fdRefs = const [],
  });

  bool get isEmpty => paths.isEmpty && fdRefs.isEmpty;
}

/// Pure Dart models and formatters for Phase 5 (#29 live Android notification progress
/// and #30 Android Share Sheet / deep-link staging) and zero-copy FD / RAM payloads.
class PendingSharePayload {
  final List<String> paths;
  final List<StagedFdRef> fdRefs;
  final List<MemoryBlobItem> memoryBlobs;
  final String? sharedText;
  final String? qrUri;
  final String? targetPeerId;

  const PendingSharePayload({
    this.paths = const [],
    this.fdRefs = const [],
    this.memoryBlobs = const [],
    this.sharedText,
    this.qrUri,
    this.targetPeerId,
  });

  bool get hasFdRefs => fdRefs.isNotEmpty;
  bool get hasMemoryBlobs => memoryBlobs.isNotEmpty;
  bool get hasFiles => paths.isNotEmpty || fdRefs.isNotEmpty || memoryBlobs.isNotEmpty;
  bool get hasText => sharedText != null && sharedText!.trim().isNotEmpty;
  bool get hasQrUri => qrUri != null && qrUri!.trim().isNotEmpty;
  bool get isEmpty => !hasFiles && !hasText && !hasQrUri;

  int get totalFileItemCount => paths.length + fdRefs.length + memoryBlobs.length;
  List<String> get fdTokens => fdRefs.map((e) => e.token).toList();

  String get summaryLabel {
    final count = totalFileItemCount;
    if (count == 1) {
      if (paths.length == 1) return _basename(paths.first);
      if (fdRefs.length == 1) return fdRefs.first.name;
      if (memoryBlobs.length == 1) {
        final b = memoryBlobs.first;
        return '${b.name} (${formatNotificationBytes(b.bytes.length)})';
      }
    }
    if (count > 1) {
      return '$count files ready to send';
    }
    if (hasText) {
      final cleaned = sharedText!.trim().replaceAll(RegExp(r'\s+'), ' ');
      if (cleaned.length <= 48) return 'Shared text: "$cleaned"';
      return 'Shared text: "${cleaned.substring(0, 45)}..."';
    }
    if (hasQrUri) {
      return 'PeerBolt pairing link';
    }
    return '';
  }

  static String _basename(String path) {
    final normalized = path.replaceAll('\\', '/');
    final idx = normalized.lastIndexOf('/');
    if (idx < 0 || idx == normalized.length - 1) return normalized;
    return normalized.substring(idx + 1);
  }

  static PendingSharePayload? fromChannelMap(Map<dynamic, dynamic>? raw) {
    if (raw == null) return null;
    final rawPaths = (raw['paths'] as List<dynamic>?)
            ?.map((e) => e.toString().trim())
            .where((p) => p.isNotEmpty)
            .toList() ??
        const <String>[];
    final rawFdRefs = (raw['fdRefs'] as List<dynamic>?)
            ?.map((e) => StagedFdRef.fromChannelMap(e as Map<dynamic, dynamic>?))
            .whereType<StagedFdRef>()
            .toList() ??
        const <StagedFdRef>[];
    final rawText = (raw['text'] as String?)?.trim();
    final rawQr = (raw['qrUri'] as String?)?.trim();
    final payload = PendingSharePayload(
      paths: rawPaths,
      fdRefs: rawFdRefs,
      sharedText: (rawText != null && rawText.isNotEmpty) ? rawText : null,
      targetPeerId: switch (raw['targetPeerId']) {
        final String v when v.trim().isNotEmpty => v.trim(),
        _ => null,
      },
      qrUri: (rawQr != null && rawQr.isNotEmpty) ? rawQr : null,
    );
    return payload.isEmpty ? null : payload;
  }
}

enum RichClipboardKind { empty, files, image, text }

/// Cross-OS clipboard snapshot supporting copied files, raw screenshots in RAM, and text.
class RichClipboardPayload {
  final RichClipboardKind kind;
  final List<String> paths;
  final List<StagedFdRef> fdRefs;
  final Uint8List? imageBytes;
  final String? imageName;
  final String? imageMime;
  final String? text;

  const RichClipboardPayload({
    this.kind = RichClipboardKind.empty,
    this.paths = const [],
    this.fdRefs = const [],
    this.imageBytes,
    this.imageName,
    this.imageMime,
    this.text,
  });

  bool get isEmpty => kind == RichClipboardKind.empty;

  PendingSharePayload? toPendingSharePayload() {
    switch (kind) {
      case RichClipboardKind.files:
        if (paths.isEmpty && fdRefs.isEmpty) return null;
        return PendingSharePayload(paths: paths, fdRefs: fdRefs);
      case RichClipboardKind.image:
        final bytes = imageBytes;
        if (bytes == null || bytes.isEmpty) return null;
        final name = (imageName != null && imageName!.trim().isNotEmpty)
            ? imageName!.trim()
            : 'Clipboard_Image.png';
        return PendingSharePayload(
          memoryBlobs: [MemoryBlobItem(name: name, bytes: bytes)],
        );
      case RichClipboardKind.text:
        final trimmed = text?.trim();
        if (trimmed == null || trimmed.isEmpty) return null;
        return PendingSharePayload(sharedText: trimmed);
      case RichClipboardKind.empty:
        return null;
    }
  }

  static RichClipboardPayload fromChannelMap(Map<dynamic, dynamic>? raw) {
    if (raw == null) return const RichClipboardPayload();
    final kindStr = raw['kind']?.toString() ?? 'empty';
    switch (kindStr) {
      case 'files':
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
        if (paths.isEmpty && fdRefs.isEmpty) return const RichClipboardPayload();
        return RichClipboardPayload(
          kind: RichClipboardKind.files,
          paths: paths,
          fdRefs: fdRefs,
        );
      case 'image':
        final rawBytes = raw['bytes'];
        Uint8List? bytes;
        if (rawBytes is Uint8List) {
          bytes = rawBytes;
        } else if (rawBytes is List<int>) {
          bytes = Uint8List.fromList(rawBytes);
        }
        if (bytes == null || bytes.isEmpty) return const RichClipboardPayload();
        return RichClipboardPayload(
          kind: RichClipboardKind.image,
          imageBytes: bytes,
          imageName: raw['name']?.toString(),
          imageMime: raw['mime']?.toString(),
        );
      case 'text':
        final text = raw['text']?.toString();
        if (text == null || text.trim().isEmpty) return const RichClipboardPayload();
        return RichClipboardPayload(kind: RichClipboardKind.text, text: text);
      default:
        return const RichClipboardPayload();
    }
  }
}

class TransferNotificationPayload {
  final String title;
  final String content;
  final int progress;
  final int max;
  final bool indeterminate;
  final int session;

  const TransferNotificationPayload({
    required this.title,
    required this.content,
    required this.progress,
    required this.max,
    required this.indeterminate,
    required this.session,
  });
}

String formatNotificationBytes(int bytes) {
  if (bytes < 1024) return '$bytes B';
  if (bytes < 1024 * 1024) return '${(bytes / 1024).toStringAsFixed(1)} KB';
  if (bytes < 1024 * 1024 * 1024) {
    return '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB';
  }
  return '${(bytes / (1024 * 1024 * 1024)).toStringAsFixed(2)} GB';
}

String formatNotificationEta(int seconds) {
  if (seconds <= 0) return '< 1s left';
  if (seconds < 60) return '${seconds}s left';
  final mins = seconds ~/ 60;
  final remSecs = seconds % 60;
  if (mins < 60) {
    return remSecs > 0 ? '${mins}m ${remSecs}s left' : '${mins}m left';
  }
  final hours = mins ~/ 60;
  final remMins = mins % 60;
  return remMins > 0 ? '${hours}h ${remMins}m left' : '${hours}h left';
}

/// Builds a concise 1 Hz notification payload for Android Foreground Service (#29).
TransferNotificationPayload buildTransferNotification({
  required int session,
  required bool isReceiving,
  required String? peerName,
  required int bytesDone,
  required int bytesTotal,
  required double speedMBps,
  required int filesDone,
  required int filesTotal,
  SpeedUnit speedUnit = SpeedUnit.mbPerSec,
}) {
  final verb = isReceiving ? 'Receiving' : 'Sending';
  final peer = (peerName != null && peerName.trim().isNotEmpty)
      ? (isReceiving ? ' from ${peerName.trim()}' : ' to ${peerName.trim()}')
      : '';

  final hasTotal = bytesTotal > 0;
  final ratio = hasTotal ? (bytesDone / bytesTotal).clamp(0.0, 1.0) : 0.0;
  final pct = (ratio * 100).round();
  final progressPermille = (ratio * 1000).round().clamp(0, 1000);

  final title = hasTotal ? '$verb$peer • $pct%' : '$verb$peer...';

  final parts = <String>[];
  if (hasTotal) {
    parts.add('${formatNotificationBytes(bytesDone)} / ${formatNotificationBytes(bytesTotal)}');
  } else if (bytesDone > 0) {
    parts.add(formatNotificationBytes(bytesDone));
  }
  if (speedMBps >= 0.05) {
    parts.add(formatSpeedFromMBps(speedMBps, speedUnit));
  }
  if (hasTotal && speedMBps >= 0.05 && bytesDone < bytesTotal) {
    final remainingBytes = bytesTotal - bytesDone;
    final etaSecs = (remainingBytes / (speedMBps * kDecimalMegabyte)).round();
    if (etaSecs >= 0 && etaSecs < 24 * 3600) {
      parts.add(formatNotificationEta(etaSecs));
    }
  } else if (filesTotal > 1) {
    parts.add('$filesDone / $filesTotal files');
  }

  final content = parts.isNotEmpty ? parts.join(' • ') : 'Transferring files...';

  return TransferNotificationPayload(
    title: title,
    content: content,
    progress: progressPermille,
    max: hasTotal ? 1000 : 0,
    indeterminate: !hasTotal,
    session: session,
  );
}
