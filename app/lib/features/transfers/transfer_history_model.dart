/// Persisted transfer history record and formatting helpers.
enum TransferDirection { sent, received }

enum TransferStatus { completed, paused, cancelled, failed }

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
  final String? destDir;
  final DateTime timestamp;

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
    this.destDir,
    required this.timestamp,
  });

  String get primaryLabel {
    if (fileNames.isEmpty) {
      return fileCount == 1 ? '1 file' : '$fileCount files';
    }
    if (fileNames.length == 1 && fileCount <= 1) {
      return fileNames.first;
    }
    final remaining = (fileCount > fileNames.length ? fileCount : fileNames.length) - 1;
    return '${fileNames.first} + $remaining more';
  }

  Map<String, dynamic> toJson() => {
        'id': id,
        'session': session,
        'direction': direction.name,
        'status': status.name,
        'peerName': peerName,
        'fileNames': fileNames,
        'fileCount': fileCount,
        'bytesTransferred': bytesTransferred,
        'totalBytes': totalBytes,
        'durationMs': durationMs,
        'avgSpeedMBps': avgSpeedMBps,
        'peakSpeedMBps': peakSpeedMBps,
        'destDir': destDir,
        'timestamp': timestamp.toIso8601String(),
      };

  factory TransferRecord.fromJson(Map<String, dynamic> json) {
    final dirStr = (json['direction'] as String?) ?? 'received';
    final statusStr = (json['status'] as String?) ?? 'completed';
    final rawFiles = (json['fileNames'] as List?) ?? const [];
    return TransferRecord(
      id: (json['id'] as String?) ?? '${json['timestamp'] ?? DateTime.now().millisecondsSinceEpoch}',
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
      destDir: json['destDir'] as String?,
      timestamp: DateTime.tryParse((json['timestamp'] as String?) ?? '') ?? DateTime.now(),
    );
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
