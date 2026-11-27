import 'dart:io';
import 'dart:math' as math;
import 'package:file_picker/file_picker.dart';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../core/engine_controller.dart';
import '../../native_channels/platform_channels.dart';

const int _kSegmentBytes = 8 * 1024 * 1024;

String formatStorageBytes(int bytes) {
  if (bytes <= 0) return '0 B';
  if (bytes < 1024) return '$bytes B';
  if (bytes < 1024 * 1024) return '${(bytes / 1024).toStringAsFixed(1)} KB';
  if (bytes < 1024 * 1024 * 1024) {
    return '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB';
  }
  return '${(bytes / (1024 * 1024 * 1024)).toStringAsFixed(2)} GB';
}

/// Partial transfers & allocated space manager (§6.11, §10.2).
class PartialTransfersScreen extends ConsumerStatefulWidget {
  final bool embedded;
  const PartialTransfersScreen({super.key, this.embedded = false});

  @override
  ConsumerState<PartialTransfersScreen> createState() =>
      _PartialTransfersScreenState();
}

class _PartialTransfersScreenState
    extends ConsumerState<PartialTransfersScreen> {
  final TextEditingController _dirController = TextEditingController();
  bool _userEditedDir = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _syncToActiveDir();
    });
  }

  void _syncToActiveDir() {
    final activeDir = ref.read(appSettingsProvider).downloadDir;
    final engineDir = ref.read(engineServiceProvider).activeDownloadDir;
    final target = activeDir.isNotEmpty ? activeDir : engineDir;
    if (target.isNotEmpty) {
      _dirController.text = target;
      ref.read(partialTransfersProvider.notifier).loadForDir(target);
    }
  }

  Future<void> _pickFolderToScan() async {
    String? picked;
    if (Platform.isAndroid) {
      picked = await SecureSharePlatformChannel.pickDirectoryZeroCopy();
    } else {
      picked = await FilePicker.platform.getDirectoryPath();
    }
    if (picked != null && picked.isNotEmpty) {
      _userEditedDir = true;
      _dirController.text = picked;
      await ref.read(appSettingsProvider.notifier).update(downloadDir: picked);
      ref.read(partialTransfersProvider.notifier).loadForDir(picked);
    }
  }

  Future<void> _confirmCleanAll(int totalBytes, int count) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Free Allocated Space?'),
        content: Text(
          'Delete all $count incomplete transfer file${count == 1 ? '' : 's'} '
          'and reclaim ${formatStorageBytes(totalBytes)} on disk?\n\n'
          'These transfers will start from 0% if sent again.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx, false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: Colors.red),
            onPressed: () => Navigator.pop(ctx, true),
            child: Text('Clean All (${formatStorageBytes(totalBytes)})'),
          ),
        ],
      ),
    );
    if (confirmed == true && mounted) {
      final freed =
          ref.read(partialTransfersProvider.notifier).deleteAllPartials();
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text('Freed ${formatStorageBytes(freed)} of allocated space'),
        ),
      );
    }
  }

  @override
  void dispose() {
    _dirController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final settings = ref.watch(appSettingsProvider);
    final partials = ref.watch(partialTransfersProvider);

    if (!_userEditedDir &&
        settings.downloadDir.isNotEmpty &&
        _dirController.text != settings.downloadDir) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        _dirController.text = settings.downloadDir;
        ref
            .read(partialTransfersProvider.notifier)
            .loadForDir(settings.downloadDir);
      });
    }

    final totalAllocated =
        partials.fold<int>(0, (sum, item) => sum + item.bytesTotal);

    final content = Column(
        children: [
          // Allocated Space Summary Banner
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 12, 12, 6),
            child: Card(
              color: totalAllocated > 0
                  ? Colors.orange.withValues(alpha: 0.12)
                  : Colors.green.withValues(alpha: 0.10),
              child: Padding(
                padding: const EdgeInsets.all(14.0),
                child: Row(
                  children: [
                    Icon(
                      totalAllocated > 0
                          ? Icons.storage_rounded
                          : Icons.check_circle_outline,
                      color: totalAllocated > 0 ? Colors.orange.shade800 : Colors.green,
                      size: 28,
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            totalAllocated > 0
                                ? '${formatStorageBytes(totalAllocated)} reserved on disk'
                                : 'No reserved partial space',
                            style: const TextStyle(
                              fontWeight: FontWeight.bold,
                              fontSize: 15,
                            ),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            totalAllocated > 0
                                ? '${partials.length} incomplete file${partials.length == 1 ? '' : 's'} — re-send to resume or clean to reclaim space.'
                                : 'All pre-allocated space is clean in this folder.',
                            style: TextStyle(
                              fontSize: 12,
                              color: Theme.of(context).colorScheme.onSurfaceVariant,
                            ),
                          ),
                        ],
                      ),
                    ),
                    if (partials.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      FilledButton.tonal(
                        style: FilledButton.styleFrom(
                          foregroundColor: Colors.red.shade700,
                        ),
                        onPressed: () =>
                            _confirmCleanAll(totalAllocated, partials.length),
                        child: const Text('Clean All'),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),

          // Active folder bar
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
            child: Row(
              children: [
                Expanded(
                  child: TextField(
                    controller: _dirController,
                    onChanged: (_) => _userEditedDir = true,
                    decoration: const InputDecoration(
                      labelText: 'Scanned Receive Folder',
                      isDense: true,
                      border: OutlineInputBorder(),
                    ),
                  ),
                ),
                const SizedBox(width: 6),
                IconButton(
                  icon: const Icon(Icons.folder_open),
                  tooltip: 'Browse folder',
                  onPressed: _pickFolderToScan,
                ),
                ElevatedButton(
                  onPressed: () {
                    ref
                        .read(partialTransfersProvider.notifier)
                        .loadForDir(_dirController.text.trim());
                  },
                  child: const Text('Scan'),
                ),
              ],
            ),
          ),

          // Partials list
          Expanded(
            child: partials.isEmpty
                ? const Center(
                    child: Padding(
                      padding: EdgeInsets.all(24.0),
                      child: Text(
                        'No incomplete (.part) files found in this folder.',
                        textAlign: TextAlign.center,
                        style: TextStyle(color: Colors.grey),
                      ),
                    ),
                  )
                : ListView.separated(
                    padding: const EdgeInsets.all(12),
                    itemCount: partials.length,
                    separatorBuilder: (_, __) => const Divider(height: 1),
                    itemBuilder: (ctx, idx) {
                      final item = partials[idx];
                      final allocated = item.bytesTotal;
                      final received = math.min(
                        item.completedSegments * _kSegmentBytes,
                        allocated,
                      );
                      final progress = item.totalSegments > 0
                          ? (item.completedSegments / item.totalSegments)
                              .clamp(0.0, 1.0)
                          : 0.0;
                      final pct = (progress * 100).toStringAsFixed(0);

                      return ListTile(
                        contentPadding: const EdgeInsets.symmetric(
                          horizontal: 8,
                          vertical: 6,
                        ),
                        leading: CircleAvatar(
                          backgroundColor: Colors.orange.withValues(alpha: 0.15),
                          child: const Icon(
                            Icons.incomplete_circle,
                            color: Colors.orange,
                          ),
                        ),
                        title: Text(
                          item.fileName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(fontWeight: FontWeight.bold),
                        ),
                        subtitle: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            const SizedBox(height: 2),
                            Text(
                              '${formatStorageBytes(received)} received ($pct%) · '
                              '${formatStorageBytes(allocated)} allocated',
                              style: const TextStyle(fontSize: 12),
                            ),
                            Text(
                              'Segments: ${item.completedSegments} / ${item.totalSegments} — re-send same file to resume',
                              style: TextStyle(
                                fontSize: 11,
                                color: Theme.of(context)
                                    .colorScheme
                                    .onSurfaceVariant,
                              ),
                            ),
                            const SizedBox(height: 6),
                            LinearProgressIndicator(value: progress),
                          ],
                        ),
                        trailing: IconButton(
                          icon: const Icon(
                            Icons.delete_forever_outlined,
                            color: Colors.red,
                          ),
                          tooltip:
                              'Delete & free ${formatStorageBytes(allocated)}',
                          onPressed: () {
                            ref
                                .read(partialTransfersProvider.notifier)
                                .deletePartial(item.partPath);
                            ScaffoldMessenger.of(context).showSnackBar(
                              SnackBar(
                                content: Text(
                                  'Deleted ${item.fileName}.part — freed ${formatStorageBytes(allocated)}',
                                ),
                              ),
                            );
                          },
                        ),
                      );
                    },
                  ),
          ),
        ],
      );

    if (widget.embedded) return content;

    return Scaffold(
      appBar: AppBar(
        title: const Text('Incomplete & Storage'),
        actions: [
          IconButton(
            icon: const Icon(Icons.refresh),
            tooltip: 'Rescan folder',
            onPressed: () {
              final dir = _dirController.text.trim();
              if (dir.isNotEmpty) {
                ref.read(partialTransfersProvider.notifier).loadForDir(dir);
              } else {
                _syncToActiveDir();
              }
            },
          ),
        ],
      ),
      body: content,
    );
  }
}
