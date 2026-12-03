/// Pure Dart models and formatters for Phase 5 (#29 live Android notification progress
/// and #30 Android Share Sheet / deep-link staging).
class PendingSharePayload {
  final List<String> paths;
  final String? sharedText;
  final String? qrUri;

  const PendingSharePayload({
    this.paths = const [],
    this.sharedText,
    this.qrUri,
  });

  bool get hasFiles => paths.isNotEmpty;
  bool get hasText => sharedText != null && sharedText!.trim().isNotEmpty;
  bool get hasQrUri => qrUri != null && qrUri!.trim().isNotEmpty;
  bool get isEmpty => !hasFiles && !hasText && !hasQrUri;

  String get summaryLabel {
    if (paths.length == 1) {
      return _basename(paths.first);
    }
    if (paths.length > 1) {
      return '${paths.length} files ready to send';
    }
    if (hasText) {
      final cleaned = sharedText!.trim().replaceAll(RegExp(r'\s+'), ' ');
      if (cleaned.length <= 48) return 'Shared text: "$cleaned"';
      return 'Shared text: "${cleaned.substring(0, 45)}..."';
    }
    if (hasQrUri) {
      return 'SecureShare pairing link';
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
    final rawText = (raw['text'] as String?)?.trim();
    final rawQr = (raw['qrUri'] as String?)?.trim();
    final payload = PendingSharePayload(
      paths: rawPaths,
      sharedText: (rawText != null && rawText.isNotEmpty) ? rawText : null,
      qrUri: (rawQr != null && rawQr.isNotEmpty) ? rawQr : null,
    );
    return payload.isEmpty ? null : payload;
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
    parts.add('${speedMBps.toStringAsFixed(1)} MB/s');
  }
  if (hasTotal && speedMBps >= 0.05 && bytesDone < bytesTotal) {
    final remainingBytes = bytesTotal - bytesDone;
    final etaSecs = (remainingBytes / (speedMBps * 1024 * 1024)).round();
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
