// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import '../../core/speed_units.dart';
import 'dart:io';
import 'dart:math' as math;
import 'package:file_picker/file_picker.dart';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../bridge_generated/models.dart';
import '../../core/app_theme.dart';
import '../../core/engine_controller.dart';
import '../../l10n/l10n.dart';
import '../../native_channels/platform_channels.dart';

const int _kSegmentBytes = 8 * 1024 * 1024;

String formatStorageBytes(
  int bytes, {
  SpeedUnit unit = SpeedUnit.mbPerSec,
}) => formatByteSize(bytes, unit: unit);

/// Folder-grouped partial transfer bucket for the Partials tab (#28).
class PartialFolderGroup {
  /// Empty string represents files directly in the root receive folder.
  final String folderPath;
  final List<FfiPartialTransfer> items;

  const PartialFolderGroup({
    required this.folderPath,
    required this.items,
  });

  bool get isRoot => folderPath.isEmpty;
  int get totalBytes => items.fold<int>(0, (sum, i) => sum + i.bytesTotal);
}

/// Extracts the parent folder path (normalized with `/`) from a partial's relative `fileName`.
String partialParentFolder(String fileName) {
  final normalized = fileName.replaceAll('\\', '/');
  final slash = normalized.lastIndexOf('/');
  if (slash <= 0) return '';
  return normalized.substring(0, slash);
}

/// Extracts the leaf filename from a partial's relative `fileName`.
String partialBaseName(String fileName) {
  final normalized = fileName.replaceAll('\\', '/');
  final slash = normalized.lastIndexOf('/');
  if (slash < 0 || slash + 1 >= normalized.length) return normalized;
  return normalized.substring(slash + 1);
}

/// Groups partial transfers by their parent subdirectory (root first, then alphabetical) (#28).
List<PartialFolderGroup> groupPartialsByFolder(List<FfiPartialTransfer> partials) {
  final buckets = <String, List<FfiPartialTransfer>>{};
  for (final item in partials) {
    final folder = partialParentFolder(item.fileName);
    buckets.putIfAbsent(folder, () => <FfiPartialTransfer>[]).add(item);
  }
  final keys = buckets.keys.toList()
    ..sort((a, b) {
      if (a.isEmpty && b.isNotEmpty) return -1;
      if (b.isEmpty && a.isNotEmpty) return 1;
      return a.compareTo(b);
    });
  return [
    for (final k in keys) PartialFolderGroup(folderPath: k, items: buckets[k]!),
  ];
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
    String? bookmark;
    if (Platform.isAndroid) {
      picked = await PeerBoltPlatformChannel.pickDirectoryZeroCopy();
    } else if (Platform.isMacOS) {
      final res = await PeerBoltPlatformChannel.pickDirectoryWithBookmark();
      picked = res?['path'];
      bookmark = res?['bookmark'];
    } else {
      picked = await FilePicker.platform.getDirectoryPath();
    }
    if (picked != null && picked.isNotEmpty) {
      _userEditedDir = true;
      _dirController.text = picked;
      await ref.read(appSettingsProvider.notifier).update(
        downloadDir: picked,
        downloadDirBookmark: bookmark,
        clearDownloadDirBookmark: bookmark == null,
      );
      ref.read(partialTransfersProvider.notifier).loadForDir(picked);
    }
  }

  Future<void> _confirmCleanAll(int totalBytes, int count) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(ctx.l10n.partialsFreeSpaceTitle),
        content: Text(
          ctx.l10n.partialsFreeSpaceBody(count, formatStorageBytes(totalBytes, unit: ref.read(appSettingsProvider).speedUnit)),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx, false),
            child: Text(ctx.l10n.actionCancel),
          ),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: Colors.red),
            onPressed: () => Navigator.pop(ctx, true),
            child: Text(ctx.l10n.partialsCleanAllWithSize(formatStorageBytes(totalBytes, unit: ref.read(appSettingsProvider).speedUnit))),
          ),
        ],
      ),
    );
    if (confirmed == true && mounted) {
      final freed =
          ref.read(partialTransfersProvider.notifier).deleteAllPartials();
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(context.l10n.partialsFreedSpace(formatStorageBytes(freed, unit: ref.read(appSettingsProvider).speedUnit))),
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
    final speedUnit = ref.watch(appSettingsProvider.select((s) => s.speedUnit));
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
    final cs = Theme.of(context).colorScheme;
    final pb = context.pbColors;
    final hPad = pbResponsiveHorizontalPadding(
      context,
      maxContentWidth: 960,
      minPadding: 14,
    );

    final content = Column(
        children: [
          // Allocated Space Summary Banner
          Padding(
            padding: EdgeInsets.fromLTRB(hPad, 12, hPad, 6),
            child: Card(
              margin: EdgeInsets.zero,
              color: totalAllocated > 0 ? pb.warningSoft : pb.successSoft,
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(16),
                side: BorderSide(
                  color: (totalAllocated > 0 ? pb.warning : pb.success)
                      .withValues(alpha: 0.3),
                ),
              ),
              child: Padding(
                padding: const EdgeInsets.all(14.0),
                child: Wrap(
                  alignment: WrapAlignment.spaceBetween,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  spacing: 12,
                  runSpacing: 10,
                  children: [
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          totalAllocated > 0
                              ? Icons.storage_rounded
                              : Icons.check_circle_outline,
                          color: totalAllocated > 0 ? pb.warning : pb.success,
                          size: 26,
                        ),
                        const SizedBox(width: 12),
                        Flexible(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                totalAllocated > 0
                                    ? context.l10n.partialsReservedOnDisk(
                                        formatStorageBytes(totalAllocated, unit: speedUnit),
                                      )
                                    : context.l10n.partialsNoReservedSpace,
                                style: const TextStyle(
                                  fontWeight: FontWeight.bold,
                                  fontSize: 15,
                                ),
                              ),
                              const SizedBox(height: 2),
                              Text(
                                totalAllocated > 0
                                    ? context.l10n.partialsIncompleteCountHint(partials.length)
                                    : context.l10n.partialsAllSpaceClean,
                                style: TextStyle(
                                  fontSize: 12,
                                  color: cs.onSurfaceVariant,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ],
                    ),
                    if (partials.isNotEmpty)
                      FilledButton.tonal(
                        style: FilledButton.styleFrom(
                          foregroundColor: cs.error,
                        ),
                        onPressed: () =>
                            _confirmCleanAll(totalAllocated, partials.length),
                        child: Text(context.l10n.partialsCleanAll),
                      ),
                  ],
                ),
              ),
            ),
          ),

          // Active folder bar
          Padding(
            padding: EdgeInsets.symmetric(horizontal: hPad, vertical: 6),
            child: Row(
              children: [
                Expanded(
                  child: TextField(
                    controller: _dirController,
                    onChanged: (_) => _userEditedDir = true,
                    decoration: InputDecoration(
                      labelText: context.l10n.partialsScannedFolderLabel,
                      isDense: true,
                      border: const OutlineInputBorder(),
                    ),
                  ),
                ),
                const SizedBox(width: 6),
                IconButton(
                  icon: const Icon(Icons.folder_open),
                  tooltip: context.l10n.partialsBrowseFolder,
                  onPressed: _pickFolderToScan,
                ),
                FilledButton.tonal(
                  onPressed: () {
                    ref
                        .read(partialTransfersProvider.notifier)
                        .loadForDir(_dirController.text.trim());
                  },
                  child: Text(context.l10n.partialsScanAction),
                ),
              ],
            ),
          ),

          // Partials list
          Expanded(
            child: partials.isEmpty
                ? Center(
                    child: Padding(
                      padding: EdgeInsets.symmetric(horizontal: hPad, vertical: 24),
                      child: Text(
                        context.l10n.partialsEmptyFolder,
                        textAlign: TextAlign.center,
                        style: TextStyle(color: cs.onSurfaceVariant),
                      ),
                    ),
                  )
                : Builder(
                    builder: (ctx) {
                      final groups = groupPartialsByFolder(partials);
                      final showHeaders =
                          groups.length > 1 || (groups.length == 1 && !groups.first.isRoot);
                      return ListView.builder(
                        padding: EdgeInsets.fromLTRB(hPad, 8, hPad, 16),
                        itemCount: groups.length,
                        itemBuilder: (ctx, gIdx) {
                          final group = groups[gIdx];
                          return Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              if (showHeaders)
                                Padding(
                                  padding: EdgeInsets.fromLTRB(4, gIdx == 0 ? 4 : 14, 4, 4),
                                  child: Row(
                                    children: [
                                      Icon(
                                        group.isRoot
                                            ? Icons.inbox_outlined
                                            : Icons.folder_outlined,
                                        size: 16,
                                        color: Theme.of(ctx).colorScheme.primary,
                                      ),
                                      const SizedBox(width: 6),
                                      Expanded(
                                        child: Text(
                                          group.isRoot ? 'Root Folder' : group.folderPath,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 12,
                                            fontWeight: FontWeight.bold,
                                            color: Theme.of(ctx).colorScheme.primary,
                                          ),
                                        ),
                                      ),
                                      Text(
                                        '${group.items.length} · ${formatStorageBytes(group.totalBytes, unit: speedUnit)}',
                                        style: TextStyle(
                                          fontSize: 11,
                                          color: Theme.of(ctx).colorScheme.onSurfaceVariant,
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              for (int i = 0; i < group.items.length; i++) ...[
                                if (i > 0) const Divider(height: 1),
                                Builder(
                                  builder: (ctx) {
                                    final item = group.items[i];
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
                                    final displayName = showHeaders
                                        ? partialBaseName(item.fileName)
                                        : item.fileName;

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
                                        displayName,
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: const TextStyle(fontWeight: FontWeight.bold),
                                      ),
                                      subtitle: Column(
                                        crossAxisAlignment: CrossAxisAlignment.start,
                                        children: [
                                          const SizedBox(height: 2),
                                          Text(
                                            context.l10n.partialsReceivedAllocated(
                                              formatStorageBytes(received, unit: speedUnit),
                                              pct,
                                              formatStorageBytes(allocated, unit: speedUnit),
                                            ),
                                            style: const TextStyle(fontSize: 12),
                                          ),
                                          Text(
                                            context.l10n.partialsSegmentsHint(
                                              item.completedSegments,
                                              item.totalSegments,
                                            ),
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
                                        tooltip: context.l10n.partialsDeleteAndFree(
                                          formatStorageBytes(allocated, unit: speedUnit),
                                        ),
                                        onPressed: () {
                                          ref
                                              .read(partialTransfersProvider.notifier)
                                              .deletePartial(item.partPath);
                                          ScaffoldMessenger.of(context).showSnackBar(
                                            SnackBar(
                                              content: Text(
                                                context.l10n.partialsDeletedFreed(
                                                  item.fileName,
                                                  formatStorageBytes(allocated, unit: speedUnit),
                                                ),
                                              ),
                                            ),
                                          );
                                        },
                                      ),
                                    );
                                  },
                                ),
                              ],
                            ],
                          );
                        },
                      );
                    },
                  ),
          ),
        ],
      );

    if (widget.embedded) return content;

    return Scaffold(
      appBar: AppBar(
        title: Text(context.l10n.partialsScreenTitle),
        actions: [
          IconButton(
            icon: const Icon(Icons.refresh),
            tooltip: context.l10n.partialsRescanFolder,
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
