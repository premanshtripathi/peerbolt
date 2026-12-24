// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:io';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../l10n/l10n.dart';
import '../../core/app_theme.dart';
import '../../core/engine_controller.dart';
import '../../native_channels/platform_channels.dart';
import 'partial_transfers_screen.dart';
import 'transfer_history_model.dart';
import '../../core/speed_units.dart';
import '../../core/speed_timeline.dart';

/// Unified Transfers Hub combining History & Metrics, Received Files Browser, and Partials.
class ActivityHubScreen extends ConsumerStatefulWidget {
  const ActivityHubScreen({super.key});

  @override
  ConsumerState<ActivityHubScreen> createState() => _ActivityHubScreenState();
}

class _ActivityHubScreenState extends ConsumerState<ActivityHubScreen>
    with SingleTickerProviderStateMixin {
  late final TabController _tabController;

  @override
  void initState() {
    super.initState();
    final initial = ref.read(activityTabIndexProvider).clamp(0, 2);
    _tabController = TabController(length: 3, vsync: this, initialIndex: initial);
    _tabController.addListener(() {
      if (!_tabController.indexIsChanging) {
        ref.read(activityTabIndexProvider.notifier).state = _tabController.index;
        if (_tabController.index == 2) {
          ref.read(partialTransfersProvider.notifier).loadActiveDir();
        }
      }
    });
  }

  @override
  void dispose() {
    _tabController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final desiredTab = ref.watch(activityTabIndexProvider).clamp(0, 2);
    if (_tabController.index != desiredTab && !_tabController.indexIsChanging) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _tabController.index != desiredTab) {
          _tabController.animateTo(desiredTab);
        }
      });
    }

    final partialsCount = ref.watch(partialTransfersProvider).length;

    final l10n = context.l10n;
    return Scaffold(
      backgroundColor: context.pbColors.hasAmbientBackdrop ? Colors.transparent : null,
      appBar: AppBar(
        title: Text(l10n.navTransfers),
        bottom: TabBar(
          controller: _tabController,
          tabs: [
            Tab(icon: const Icon(Icons.history), text: l10n.tabHistory),
            Tab(icon: const Icon(Icons.folder_copy_outlined), text: l10n.tabReceived),
            Tab(
              icon: Badge(
                isLabelVisible: partialsCount > 0,
                label: Text('$partialsCount'),
                child: const Icon(Icons.incomplete_circle),
              ),
              text: l10n.tabPartials,
            ),
          ],
        ),
      ),
      body: TabBarView(
        controller: _tabController,
        children: const [
          _TransferHistoryTab(),
          _ReceivedFilesTab(),
          PartialTransfersScreen(embedded: true),
        ],
      ),
    );
  }
}

class _TransferHistoryTab extends ConsumerStatefulWidget {
  const _TransferHistoryTab();

  @override
  ConsumerState<_TransferHistoryTab> createState() => _TransferHistoryTabState();
}

class _TransferHistoryTabState extends ConsumerState<_TransferHistoryTab> {
  bool _selectionMode = false;
  final Set<String> _selectedIds = <String>{};

  void _toggleSelection(String id) {
    setState(() {
      if (_selectedIds.contains(id)) {
        _selectedIds.remove(id);
        if (_selectedIds.isEmpty) {
          _selectionMode = false;
        }
      } else {
        _selectionMode = true;
        _selectedIds.add(id);
      }
    });
  }

  void _exitSelectionMode() {
    setState(() {
      _selectionMode = false;
      _selectedIds.clear();
    });
  }

  void _showJsonExportSheet(BuildContext context, List<TransferRecord> records) {
    if (records.isEmpty) return;
    bool anonymized = true;

    showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      constraints: const BoxConstraints(maxWidth: 640),
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
      ),
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setModalState) {
          final jsonText = exportHistoryRecordsJson(records, anonymized: anonymized);
          return SafeArea(
            child: Padding(
              padding: const EdgeInsets.fromLTRB(20, 16, 20, 20),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Icon(Icons.data_object_rounded, color: Theme.of(ctx).colorScheme.primary),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          ctx.l10n.activityExportRecordsTitle(records.length),
                          style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 16),
                        ),
                      ),
                      IconButton(
                        icon: const Icon(Icons.close),
                        onPressed: () => Navigator.pop(ctx),
                      ),
                    ],
                  ),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    dense: true,
                    title: Text(
                      ctx.l10n.activityAnonymizedTitle,
                      style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13),
                    ),
                    subtitle: Text(
                      anonymized
                          ? 'Redacts peer names, IPs, filenames, and local paths while keeping full metrics.'
                          : 'Includes full peer names, filenames, and local receive paths.',
                      style: const TextStyle(fontSize: 11),
                    ),
                    value: anonymized,
                    onChanged: (val) => setModalState(() => anonymized = val),
                  ),
                  const SizedBox(height: 8),
                  Container(
                    width: double.infinity,
                    constraints: const BoxConstraints(maxHeight: 280),
                    padding: const EdgeInsets.all(12),
                    decoration: BoxDecoration(
                      color: Theme.of(ctx).colorScheme.surfaceContainerHighest,
                      borderRadius: BorderRadius.circular(10),
                    ),
                    child: SingleChildScrollView(
                      child: SelectableText(
                        jsonText,
                        style: const TextStyle(fontFamily: 'monospace', fontSize: 11),
                      ),
                    ),
                  ),
                  const SizedBox(height: 14),
                  Row(
                    mainAxisAlignment: MainAxisAlignment.end,
                    children: [
                      TextButton(
                        onPressed: () => Navigator.pop(ctx),
                        child: Text(ctx.l10n.actionClose),
                      ),
                      const SizedBox(width: 8),
                      FilledButton.icon(
                        icon: const Icon(Icons.copy_rounded, size: 18),
                        label: Text(anonymized ? 'Copy Anonymized JSON' : 'Copy Full JSON'),
                        onPressed: () async {
                          final messenger = ScaffoldMessenger.of(context);
                          await Clipboard.setData(ClipboardData(text: jsonText));
                          if (ctx.mounted) {
                            Navigator.pop(ctx);
                          }
                          if (mounted && context.mounted) {
                            messenger.showSnackBar(
                              SnackBar(
                                content: Text(
                                  anonymized
                                      ? context.l10n.activityCopiedAnonRecords(records.length)
                                      : context.l10n.activityCopiedRecords(records.length),
                                ),
                              ),
                            );
                          }
                        },
                      ),
                    ],
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
  }

  void _showRecordDetails(BuildContext context, TransferRecord rec) {
    final filesLabel = (rec.filesTotal != null &&
            rec.filesCompleted != null &&
            rec.filesTotal! > 0 &&
            rec.filesCompleted != rec.filesTotal)
        ? '${rec.filesCompleted} / ${rec.filesTotal}'
        : '${rec.filesTotal ?? rec.fileCount}';

    showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      constraints: const BoxConstraints(maxWidth: 640),
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
      ),
      builder: (ctx) => SafeArea(
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Icon(
                      rec.direction == TransferDirection.sent
                          ? Icons.upload_rounded
                          : Icons.download_rounded,
                      color: Theme.of(ctx).colorScheme.primary,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        rec.direction == TransferDirection.sent
                            ? ctx.l10n.activitySentTo(rec.peerName)
                            : ctx.l10n.activityReceivedFrom(rec.peerName),
                        style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 16),
                      ),
                    ),
                  ],
                ),
                const Divider(height: 20),
                Wrap(
                  spacing: 10,
                  runSpacing: 8,
                  children: [
                    _MetricPill(label: ctx.l10n.metricStatus, value: rec.status.name.toUpperCase()),
                    _MetricPill(
                      label: ctx.l10n.metricSize,
                      value: rec.totalBytes > 0 && rec.bytesTransferred != rec.totalBytes
                          ? '${formatTransferBytes(rec.bytesTransferred, unit: ref.read(appSettingsProvider).speedUnit)} / ${formatTransferBytes(rec.totalBytes, unit: ref.read(appSettingsProvider).speedUnit)}'
                          : formatTransferBytes(rec.bytesTransferred, unit: ref.read(appSettingsProvider).speedUnit),
                    ),
                    _MetricPill(label: ctx.l10n.metricDuration, value: formatDurationMs(rec.durationMs)),
                    _MetricPill(
                      label: ctx.l10n.metricAvgSpeed,
                      value: formatSpeedFromMBps(
                        rec.avgSpeedMBps,
                        ref.read(appSettingsProvider).speedUnit,
                      ),
                    ),
                    _MetricPill(
                      label: ctx.l10n.metricPeakSpeed,
                      value: formatSpeedFromMBps(
                        rec.peakSpeedMBps,
                        ref.read(appSettingsProvider).speedUnit,
                      ),
                    ),
                    if (rec.transferSpeedMBps != null && rec.transferSpeedMBps! > 0)
                      _MetricPill(
                        label: ctx.l10n.metricNetworkSpeed,
                        value: formatSpeedFromMBps(
                          rec.transferSpeedMBps!,
                          ref.read(appSettingsProvider).speedUnit,
                        ),
                      ),
                    if (rec.transferDurationMs != null &&
                        rec.transferDurationMs! > 0 &&
                        rec.finalizeDurationMs != null &&
                        rec.finalizeDurationMs! > 0)
                      _MetricPill(
                        label: ctx.l10n.metricTransferSaving,
                        value:
                            '${formatDurationMs(rec.transferDurationMs!)} / ${formatDurationMs(rec.finalizeDurationMs!)}',
                      ),
                    _MetricPill(label: ctx.l10n.metricFiles, value: filesLabel),
                    if (rec.skippedSymlinks > 0)
                      _MetricPill(
                        label: ctx.l10n.metricSymlinksSkipped,
                        value: '${rec.skippedSymlinks}',
                      ),
                    if (rec.transferMethod != null)
                      _MetricPill(label: ctx.l10n.metricMethod, value: rec.transferMethod!),
                    if (rec.discoveredMedium != null)
                      _MetricPill(label: ctx.l10n.metricLink, value: rec.discoveredMedium!),
                    if (rec.transportMedium != null && rec.transportMedium != rec.discoveredMedium)
                      _MetricPill(label: ctx.l10n.metricActivePath, value: rec.transportMedium!),
                    if (rec.connectionCount != null)
                      _MetricPill(label: ctx.l10n.metricStreams, value: '${rec.connectionCount} TCP'),
                    if (rec.rttMs != null)
                      _MetricPill(label: ctx.l10n.metricRtt, value: '${rec.rttMs} ms'),
                    if (rec.stageAttribution != null &&
                          rec.stageAttribution!['bottleneck'] != null)
                      _MetricPill(
                        label: ctx.l10n.metricBottleneck,
                        value: rec.stageAttribution!['bottleneck'].toString(),
                      ),
                    if (rec.tcpStats != null &&
                          (rec.tcpStats!['total_retrans'] as num?) != null)
                      _MetricPill(
                        label: ctx.l10n.metricTcpRetrans,
                        value: '${rec.tcpStats!['total_retrans']}',
                      ),
                    if (rec.tcpStats != null &&
                          ((rec.tcpStats!['rtt_us'] as num?)?.toInt() ?? 0) > 0)
                      _MetricPill(
                        label: ctx.l10n.metricKernelRtt,
                        value:
                            '${(((rec.tcpStats!['rtt_us'] as num).toDouble()) / 1000.0).toStringAsFixed(1)} ms',
                      ),
                    if (rec.wifiTelemetry != null &&
                        (rec.wifiTelemetry!['wifiStandard'] != null ||
                            rec.wifiTelemetry!['band'] != null))
                      _MetricPill(
                        label: ctx.l10n.metricWifi,
                        value: [
                          if (rec.wifiTelemetry!['wifiStandard'] != null)
                            rec.wifiTelemetry!['wifiStandard'].toString(),
                          if (rec.wifiTelemetry!['band'] != null)
                            rec.wifiTelemetry!['band'].toString(),
                        ].join(' · '),
                      ),
                    if (rec.wifiTelemetry != null &&
                        rec.wifiTelemetry!['rssiDbm'] != null)
                      _MetricPill(
                        label: ctx.l10n.metricSignal,
                        value: '${rec.wifiTelemetry!['rssiDbm']} dBm',
                      ),
                    if (rec.wifiTelemetry != null &&
                        rec.wifiTelemetry!['linkSpeedMbps'] != null)
                      _MetricPill(
                        label: ctx.l10n.metricPhyLink,
                        value: '${rec.wifiTelemetry!['linkSpeedMbps']} Mbps',
                      ),
                    if (rec.collisionPolicy != null)
                      _MetricPill(
                        label: ctx.l10n.metricCollision,
                        value: formatCollisionPolicyLabel(rec.collisionPolicy!),
                      ),
                    if (rec.streamsPeak != null && rec.streamsPeak != rec.connectionCount)
                      _MetricPill(label: ctx.l10n.metricPeakStreams, value: '${rec.streamsPeak} TCP'),
                    if (rec.cipherSuite != null)
                      _MetricPill(label: ctx.l10n.metricCipher, value: rec.cipherSuite!),
                    if (rec.cryptoResolver != null)
                      _MetricPill(label: ctx.l10n.metricCryptoBackend, value: rec.cryptoResolver!),
                    if (rec.zstdUsed == true && rec.wireBytes != null && rec.bytesTransferred > 0)
                      _MetricPill(
                        label: ctx.l10n.metricCompression,
                        value:
                            'Zstd (${formatTransferBytes(rec.wireBytes!, unit: ref.read(appSettingsProvider).speedUnit)} wire)',
                      )
                    else if (rec.zstdUsed == false)
                      _MetricPill(label: ctx.l10n.metricCompression, value: ctx.l10n.metricCompressionRaw),
                    if (rec.wasResumed)
                      _MetricPill(
                        label: ctx.l10n.metricResumed,
                        value: ctx.l10n.metricResumedReused(formatTransferBytes(rec.resumedBytes!, unit: ref.read(appSettingsProvider).speedUnit)),
                      ),
                    if ((rec.hashRetries ?? 0) > 0)
                      _MetricPill(label: ctx.l10n.metricHashRetries, value: '${rec.hashRetries}'),
                    if (rec.peerOsVersion != null || rec.peerDeviceOs != null)
                      _MetricPill(
                        label: ctx.l10n.metricPeerOs,
                        value: rec.peerOsVersion ?? rec.peerDeviceOs!.toUpperCase(),
                      ),
                    if (rec.peerAppVersion != null)
                      _MetricPill(label: ctx.l10n.metricPeerApp, value: 'v${rec.peerAppVersion}'),
                    if (rec.localOsVersion != null || rec.localPlatform != null)
                      _MetricPill(
                        label: ctx.l10n.metricPlatform,
                        value: rec.localOsVersion ?? rec.localPlatform!.toUpperCase(),
                      ),
                  ],
                ),
                if (rec.speedTimeline.length >= 2) ...[
                  const SizedBox(height: 12),
                  Text(
                    ctx.l10n.activityThroughputTimeline,
                    style: Theme.of(ctx).textTheme.labelMedium?.copyWith(
                          fontWeight: FontWeight.w600,
                        ),
                  ),
                  const SizedBox(height: 6),
                  SpeedSparklineChart(
                    samples: rec.speedTimeline,
                    speedUnit: ref.read(appSettingsProvider).speedUnit,
                    height: 68,
                  ),
                ],
                if (rec.errorCode != null || rec.errorDetail != null) ...[
                  const SizedBox(height: 12),
                  Container(
                    width: double.infinity,
                    padding: const EdgeInsets.all(10),
                    decoration: BoxDecoration(
                      color: Colors.red.withValues(alpha: 0.12),
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: Text(
                      '${rec.errorCode ?? "Error"}'
                      '${rec.wireErrorCode != null ? " (0x${rec.wireErrorCode!.toRadixString(16).padLeft(2, "0")})" : ""}'
                      '${rec.errorDetail != null ? ": ${rec.errorDetail}" : ""}',
                      style: const TextStyle(fontSize: 12, color: Colors.redAccent),
                    ),
                  ),
                ],
                if (rec.destDir != null && rec.destDir!.isNotEmpty) ...[
                  const SizedBox(height: 12),
                  Text(
                    ctx.l10n.activitySavedTo(rec.destDir!),
                    style: TextStyle(
                      fontSize: 12,
                      color: Theme.of(ctx).colorScheme.onSurfaceVariant,
                    ),
                  ),
                ],
                if (rec.fileNames.isNotEmpty) ...[
                  const SizedBox(height: 12),
                  Text(ctx.l10n.activityItemsHeading, style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 13)),
                  const SizedBox(height: 4),
                  ConstrainedBox(
                    constraints: const BoxConstraints(maxHeight: 140),
                    child: ListView.builder(
                      shrinkWrap: true,
                      itemCount: rec.fileNames.length,
                      itemBuilder: (_, i) => Text(
                        '• ${rec.fileNames[i]}',
                        style: const TextStyle(fontSize: 12),
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  ),
                ],
                const SizedBox(height: 14),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  alignment: WrapAlignment.end,
                  children: [
                    OutlinedButton.icon(
                      icon: const Icon(Icons.data_object_rounded, size: 18),
                      label: Text(ctx.l10n.activityExportJson),
                      onPressed: () {
                        Navigator.pop(ctx);
                        _showJsonExportSheet(context, [rec]);
                      },
                    ),
                    if (rec.destDir != null && rec.destDir!.isNotEmpty)
                      FilledButton.tonalIcon(
                        icon: const Icon(Icons.folder_open, size: 18),
                        label: Text(ctx.l10n.activityOpenFolder),
                        onPressed: () {
                          Navigator.pop(ctx);
                          PeerBoltPlatformChannel.openFolder(rec.destDir!);
                        },
                      ),
                    TextButton(
                      onPressed: () => Navigator.pop(ctx),
                      child: Text(ctx.l10n.actionClose),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final history = ref.watch(transferHistoryProvider);
    final speedUnit = ref.watch(
      appSettingsProvider.select((s) => s.speedUnit),
    );
    final validIds = history.map((r) => r.id).toSet();
    _selectedIds.removeWhere((id) => !validIds.contains(id));

    final totalBytes = history
        .where((r) => r.status == TransferStatus.completed)
        .fold<int>(0, (sum, r) => sum + r.bytesTransferred);
    final completedCount =
        history.where((r) => r.status == TransferStatus.completed).length;

    final selectedRecords =
        history.where((r) => _selectedIds.contains(r.id)).toList();

    final cs = Theme.of(context).colorScheme;
    final pb = context.pbColors;
    final hPad = pbResponsiveHorizontalPadding(
      context,
      maxContentWidth: 960,
      minPadding: 14,
    );

    final historyActions = <Widget>[
      TextButton.icon(
        icon: const Icon(Icons.checklist_rounded, size: 18),
        label: Text(context.l10n.activitySelectAction),
        onPressed: () => setState(() => _selectionMode = true),
      ),
      TextButton(
        onPressed: () async {
          final ok = await showDialog<bool>(
            context: context,
            builder: (ctx) => AlertDialog(
              title: Text(ctx.l10n.activityClearHistoryTitle),
              content: Text(ctx.l10n.activityClearHistoryBody),
              actions: [
                TextButton(
                  onPressed: () => Navigator.pop(ctx, false),
                  child: Text(ctx.l10n.actionCancel),
                ),
                FilledButton(
                  onPressed: () => Navigator.pop(ctx, true),
                  child: Text(ctx.l10n.activityClearLog),
                ),
              ],
            ),
          );
          if (ok == true) {
            await ref.read(transferHistoryProvider.notifier).clearAll();
          }
        },
        child: Text(context.l10n.activityClearAction),
      ),
    ];

    return Column(
      children: [
        Padding(
          padding: EdgeInsets.fromLTRB(hPad, 12, hPad, 6),
          child: Card(
            margin: EdgeInsets.zero,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              child: _selectionMode
                  ? Wrap(
                      crossAxisAlignment: WrapCrossAlignment.center,
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        IconButton(
                          icon: const Icon(Icons.close),
                          tooltip: context.l10n.activityCancelSelection,
                          onPressed: _exitSelectionMode,
                        ),
                        Text(
                          context.l10n.activitySelectedCount(selectedRecords.length),
                          style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 14),
                        ),
                        TextButton(
                          onPressed: () {
                            setState(() {
                              if (_selectedIds.length == history.length) {
                                _selectedIds.clear();
                              } else {
                                _selectedIds
                                  ..clear()
                                  ..addAll(history.map((r) => r.id));
                              }
                            });
                          },
                          child: Text(
                            _selectedIds.length == history.length ? 'None' : 'All',
                          ),
                        ),
                        FilledButton.icon(
                          icon: const Icon(Icons.data_object_rounded, size: 16),
                          label: const Text('JSON'),
                          onPressed: selectedRecords.isEmpty
                              ? null
                              : () => _showJsonExportSheet(context, selectedRecords),
                        ),
                      ],
                    )
                  : LayoutBuilder(
                      builder: (hdrCtx, hdrConstraints) {
                        final stackHdr = hdrConstraints.maxWidth < 460 ||
                            MediaQuery.textScalerOf(hdrCtx).scale(14) >= 20;
                        final summaryRow = Row(
                          children: [
                            Container(
                              width: 38,
                              height: 38,
                              decoration: BoxDecoration(
                                color: cs.primaryContainer,
                                borderRadius: BorderRadius.circular(11),
                              ),
                              child: Icon(Icons.speed_rounded, color: cs.primary, size: 20),
                            ),
                            const SizedBox(width: 12),
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Text(
                                    context.l10n.activityCompletedTotal(
                                      completedCount,
                                      formatTransferBytes(totalBytes, unit: speedUnit),
                                    ),
                                    style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 14),
                                  ),
                                  Text(
                                    context.l10n.activityRecordedTransfers(history.length),
                                    style: TextStyle(
                                      fontSize: 12,
                                      color: cs.onSurfaceVariant,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            if (!stackHdr && history.isNotEmpty) ...historyActions,
                          ],
                        );
                        if (!stackHdr || history.isEmpty) return summaryRow;
                        return Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            summaryRow,
                            const SizedBox(height: 6),
                            Wrap(
                              alignment: WrapAlignment.end,
                              spacing: 4,
                              runSpacing: 4,
                              children: historyActions,
                            ),
                          ],
                        );
                      },
                    ),
            ),
          ),
        ),
        Expanded(
          child: history.isEmpty
              ? Center(
                  child: Padding(
                    padding: EdgeInsets.symmetric(horizontal: hPad, vertical: 24),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Container(
                          width: 56,
                          height: 56,
                          decoration: BoxDecoration(
                            color: cs.surfaceContainerHigh,
                            borderRadius: BorderRadius.circular(16),
                          ),
                          child: Icon(Icons.history_rounded, size: 28, color: cs.onSurfaceVariant),
                        ),
                        const SizedBox(height: 12),
                        Text(
                          context.l10n.activityHistoryEmpty,
                          textAlign: TextAlign.center,
                          style: TextStyle(color: cs.onSurfaceVariant),
                        ),
                      ],
                    ),
                  ),
                )
              : ListView.separated(
                  padding: EdgeInsets.fromLTRB(hPad, 6, hPad, 16),
                  itemCount: history.length,
                  separatorBuilder: (_, __) => const Divider(height: 1),
                  itemBuilder: (ctx, idx) {
                    final rec = history[idx];
                    final isSent = rec.direction == TransferDirection.sent;
                    final isSelected = _selectedIds.contains(rec.id);
                    final (Color statusColor, IconData statusIcon) = switch (rec.status) {
                      TransferStatus.completed => (
                          pb.success,
                          isSent ? Icons.upload_rounded : Icons.download_rounded
                        ),
                      TransferStatus.paused => (pb.warning, Icons.pause_circle_outline),
                      TransferStatus.cancelled => (pb.warning, Icons.cancel_outlined),
                      TransferStatus.failed => (cs.error, Icons.error_outline),
                    };
                    final metaLine = rec.metadataSummary;

                    return ListTile(
                      selected: isSelected,
                      onLongPress: () => _toggleSelection(rec.id),
                      onTap: () {
                        if (_selectionMode) {
                          _toggleSelection(rec.id);
                        } else {
                          _showRecordDetails(ctx, rec);
                        }
                      },
                      leading: _selectionMode
                          ? Checkbox(
                              value: isSelected,
                              onChanged: (_) => _toggleSelection(rec.id),
                            )
                          : CircleAvatar(
                              backgroundColor: statusColor.withValues(alpha: 0.14),
                              child: Icon(statusIcon, color: statusColor),
                            ),
                      title: Row(
                        children: [
                          Expanded(
                            child: Text(
                              rec.primaryLabel,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(fontWeight: FontWeight.w600),
                            ),
                          ),
                          if (rec.wasResumed) ...[
                            const SizedBox(width: 6),
                            Container(
                              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                              decoration: BoxDecoration(
                                color: Colors.teal.withValues(alpha: 0.14),
                                borderRadius: BorderRadius.circular(6),
                              ),
                              child: Text(
                                context.l10n.metricResumed,
                                style: const TextStyle(
                                  fontSize: 10,
                                  fontWeight: FontWeight.w600,
                                  color: Colors.teal,
                                ),
                              ),
                            ),
                          ],
                        ],
                      ),
                      subtitle: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            isSent
                                ? context.l10n.activityToPeerTime(
                                    rec.peerName,
                                    formatRelativeTime(rec.timestamp),
                                  )
                                : context.l10n.activityFromPeerTime(
                                    rec.peerName,
                                    formatRelativeTime(rec.timestamp),
                                  ),
                            style: const TextStyle(fontSize: 12),
                          ),
                          if (metaLine.isNotEmpty) ...[
                            const SizedBox(height: 2),
                            Text(
                              metaLine,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 11,
                                color: Theme.of(ctx).colorScheme.primary,
                              ),
                            ),
                          ],
                          const SizedBox(height: 2),
                          Text(
                            context.l10n.activityRowMetrics(
                              formatTransferBytes(rec.bytesTransferred, unit: speedUnit),
                              formatSpeedFromMBps(rec.avgSpeedMBps, speedUnit),
                              formatSpeedFromMBps(rec.peakSpeedMBps, speedUnit),
                              formatDurationMs(rec.durationMs),
                            ) +
                                (rec.skippedSymlinks > 0
                                    ? context.l10n.activitySkippedSymlinksSuffix(
                                        rec.skippedSymlinks,
                                      )
                                    : ''),
                            style: TextStyle(
                              fontSize: 11,
                              color: Theme.of(ctx).colorScheme.onSurfaceVariant,
                            ),
                          ),
                        ],
                      ),
                      isThreeLine: true,
                      trailing: _selectionMode
                          ? null
                          : IconButton(
                              icon: const Icon(Icons.close, size: 18),
                              tooltip: context.l10n.activityRemoveFromHistory,
                              onPressed: () =>
                                  ref.read(transferHistoryProvider.notifier).deleteById(rec.id),
                            ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}

class _MetricPill extends StatelessWidget {
  final String label;
  final String value;

  const _MetricPill({required this.label, required this.value});

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      decoration: BoxDecoration(
        color: Theme.of(context).colorScheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            label,
            style: TextStyle(
              fontSize: 10,
              color: Theme.of(context).colorScheme.onSurfaceVariant,
            ),
          ),
          Text(
            value,
            style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
          ),
        ],
      ),
    );
  }
}

class _ReceivedEntry {
  final String path;
  final String name;
  final bool isDir;
  final int sizeBytes;
  final DateTime modified;

  const _ReceivedEntry({
    required this.path,
    required this.name,
    required this.isDir,
    required this.sizeBytes,
    required this.modified,
  });
}

class _ReceivedFilesTab extends ConsumerStatefulWidget {
  const _ReceivedFilesTab();

  @override
  ConsumerState<_ReceivedFilesTab> createState() => _ReceivedFilesTabState();
}

class _ReceivedFilesTabState extends ConsumerState<_ReceivedFilesTab> {
  List<_ReceivedEntry> _entries = const [];
  bool _loading = true;
  String _loadedDir = '';

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _loadFiles());
  }

  Future<void> _loadFiles() async {
    final settingsDir = ref.read(appSettingsProvider).downloadDir;
    final engineDir = ref.read(engineServiceProvider).activeDownloadDir;
    final dirPath = settingsDir.isNotEmpty ? settingsDir : engineDir;
    if (dirPath.isEmpty) {
      if (mounted) setState(() => _loading = false);
      return;
    }

    if (mounted) setState(() => _loading = true);
    final items = <_ReceivedEntry>[];
    try {
      if (PeerBoltEngineService.isAndroidScopedStorageUri(dirPath)) {
        final scopedEntries = await PeerBoltPlatformChannel.listScopedReceivedFiles(dirPath);
        for (final entry in scopedEntries) {
          final name = (entry['name'] as String?) ?? '';
          final path = (entry['path'] as String?) ?? '';
          if (name.isEmpty || path.isEmpty) continue;
          final isDir = entry['isDir'] == true;
          final sizeBytes = (entry['sizeBytes'] as num?)?.toInt() ?? 0;
          final modifiedMs = (entry['modifiedMs'] as num?)?.toInt() ?? 0;
          items.add(
            _ReceivedEntry(
              path: path,
              name: name,
              isDir: isDir,
              sizeBytes: sizeBytes,
              modified: DateTime.fromMillisecondsSinceEpoch(modifiedMs),
            ),
          );
        }
        items.sort((a, b) => b.modified.compareTo(a.modified));
      } else {
        final dir = Directory(dirPath);
        if (await dir.exists()) {
          await for (final entity in dir.list(followLinks: false)) {
            final name = entity.path.split(Platform.pathSeparator).last;
            if (name.startsWith('.') || name.endsWith('.pbpart')) continue;
            final stat = await entity.stat();
            items.add(
              _ReceivedEntry(
                path: entity.path,
                name: name,
                isDir: entity is Directory,
                sizeBytes: stat.size,
                modified: stat.modified,
              ),
            );
          }
          items.sort((a, b) => b.modified.compareTo(a.modified));
        }
      }
    } catch (e) {
      debugPrint('Failed listing received files in $dirPath: $e');
    }

    if (mounted) {
      setState(() {
        _loadedDir = dirPath;
        _entries = items;
        _loading = false;
      });
    }
  }

  IconData _iconForFile(String name, bool isDir) {
    if (isDir) return Icons.folder_rounded;
    final lower = name.toLowerCase();
    if (lower.endsWith('.jpg') ||
        lower.endsWith('.jpeg') ||
        lower.endsWith('.png') ||
        lower.endsWith('.webp') ||
        lower.endsWith('.gif') ||
        lower.endsWith('.heic')) {
      return Icons.image_outlined;
    }
    if (lower.endsWith('.mp4') ||
        lower.endsWith('.mkv') ||
        lower.endsWith('.mov') ||
        lower.endsWith('.webm') ||
        lower.endsWith('.avi')) {
      return Icons.movie_outlined;
    }
    if (lower.endsWith('.mp3') ||
        lower.endsWith('.flac') ||
        lower.endsWith('.wav') ||
        lower.endsWith('.m4a')) {
      return Icons.audiotrack_outlined;
    }
    if (lower.endsWith('.zip') ||
        lower.endsWith('.tar') ||
        lower.endsWith('.gz') ||
        lower.endsWith('.7z') ||
        lower.endsWith('.rar')) {
      return Icons.archive_outlined;
    }
    if (lower.endsWith('.pdf') || lower.endsWith('.doc') || lower.endsWith('.docx')) {
      return Icons.description_outlined;
    }
    if (lower.endsWith('.apk')) return Icons.android;
    return Icons.insert_drive_file_outlined;
  }

  Future<void> _deleteEntry(_ReceivedEntry entry) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(ctx.l10n.activityDeleteFileTitle),
        content: Text(
          ctx.l10n.activityDeleteFileBody(
            entry.name,
            formatTransferBytes(entry.sizeBytes, unit: ref.read(appSettingsProvider).speedUnit),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx, false),
            child: Text(ctx.l10n.actionCancel),
          ),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: Colors.red),
            onPressed: () => Navigator.pop(ctx, true),
            child: Text(ctx.l10n.actionDelete),
          ),
        ],
      ),
    );
    if (ok != true) return;

    try {
      if (PeerBoltEngineService.isAndroidScopedStorageUri(entry.path)) {
        final deleted = await PeerBoltPlatformChannel.deleteScopedEntry(entry.path);
        if (!deleted) {
          throw StateError('Unable to delete item in Android Scoped Storage');
        }
      } else if (entry.isDir) {
        await Directory(entry.path).delete(recursive: true);
      } else {
        await File(entry.path).delete();
      }
      await _loadFiles();
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.activityDeleteFailed(formatUserFacingError(e, l10n: context.l10n))), backgroundColor: Colors.red),
        );
      }
    }
  }

  Future<void> _rescanGallery() async {
    final filePaths = <String>[];
    for (final e in _entries) {
      if (!e.isDir) {
        filePaths.add(e.path);
      } else {
        try {
          await for (final child
              in Directory(e.path).list(recursive: true, followLinks: false)) {
            if (child is File) {
              final base = child.path.split(Platform.pathSeparator).last;
              if (base.endsWith('.pbpart') || base == '.peerbolt.journal') continue;
              filePaths.add(child.path);
            }
          }
        } catch (_) {}
      }
    }
    if (filePaths.isEmpty) return;
    await PeerBoltPlatformChannel.scanMediaFiles(filePaths);
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.activityIndexedGallery(filePaths.length))),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final receivedSpeedUnit = ref.watch(appSettingsProvider.select((s) => s.speedUnit));
    final activeDir = ref.watch(appSettingsProvider).downloadDir;
    if (activeDir.isNotEmpty && activeDir != _loadedDir && !_loading) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _loadFiles());
    }

    ref.listen<List<TransferRecord>>(transferHistoryProvider, (prev, next) {
      if (prev != null && next.length != prev.length) {
        _loadFiles();
      }
    });

    final totalSize = _entries.fold<int>(0, (sum, e) => sum + e.sizeBytes);

    final cs = Theme.of(context).colorScheme;
    final hPad = pbResponsiveHorizontalPadding(
      context,
      maxContentWidth: 960,
      minPadding: 14,
    );

    Widget buildEntryCard(BuildContext ctx, _ReceivedEntry entry) {
      return Card(
        margin: EdgeInsets.zero,
        child: ListTile(
          contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
          leading: Container(
            width: 40,
            height: 40,
            decoration: BoxDecoration(
              color: entry.isDir ? cs.primaryContainer : cs.surfaceContainerHigh,
              borderRadius: BorderRadius.circular(11),
            ),
            child: Icon(
              _iconForFile(entry.name, entry.isDir),
              color: entry.isDir ? cs.primary : cs.onSurfaceVariant,
              size: 20,
            ),
          ),
          title: Text(
            entry.name,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14),
          ),
          subtitle: Text(
            '${entry.isDir ? context.l10n.activityFolderLabel : formatTransferBytes(entry.sizeBytes, unit: receivedSpeedUnit)} · '
            '${formatRelativeTime(entry.modified)}',
            style: TextStyle(fontSize: 12, color: cs.onSurfaceVariant),
          ),
          onTap: () async {
            final opened = entry.isDir
                ? await PeerBoltPlatformChannel.openFolder(entry.path)
                : await PeerBoltPlatformChannel.openFile(entry.path);
            if (!opened && ctx.mounted) {
              ScaffoldMessenger.of(ctx).showSnackBar(
                SnackBar(
                  content: Text(context.l10n.activityNoAppToOpen),
                ),
              );
            }
          },
          trailing: IconButton(
            icon: Icon(Icons.delete_outline, color: cs.error),
            tooltip: context.l10n.activityDeleteFileTooltip,
            onPressed: () => _deleteEntry(entry),
          ),
        ),
      );
    }

    return Column(
      children: [
        Padding(
          padding: EdgeInsets.fromLTRB(hPad, 12, hPad, 6),
          child: Card(
            margin: EdgeInsets.zero,
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    children: [
                      Container(
                        width: 36,
                        height: 36,
                        decoration: BoxDecoration(
                          color: cs.primaryContainer,
                          borderRadius: BorderRadius.circular(10),
                        ),
                        child: Icon(Icons.folder_special_outlined, color: cs.primary, size: 20),
                      ),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Text(
                          _loadedDir.isNotEmpty
                              ? PeerBoltEngineService.formatDisplayDownloadDir(_loadedDir)
                              : 'Receive folder',
                          style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 12.5),
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                      IconButton(
                        icon: const Icon(Icons.refresh),
                        tooltip: context.l10n.activityRefreshFiles,
                        onPressed: _loadFiles,
                      ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  Wrap(
                    alignment: WrapAlignment.spaceBetween,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      Text(
                        context.l10n.activityItemsWithSize(
                          _entries.length,
                          formatTransferBytes(totalSize, unit: receivedSpeedUnit),
                        ),
                        style: TextStyle(
                          fontSize: 12,
                          color: cs.onSurfaceVariant,
                        ),
                      ),
                      Wrap(
                        spacing: 6,
                        runSpacing: 6,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          if (Platform.isAndroid &&
                              _entries.isNotEmpty &&
                              !PeerBoltEngineService.isAndroidScopedStorageUri(_loadedDir))
                            TextButton.icon(
                              icon: const Icon(Icons.photo_library_outlined, size: 16),
                              label: Text(context.l10n.activityScanGallery),
                              onPressed: _rescanGallery,
                            ),
                          FilledButton.tonalIcon(
                            icon: const Icon(Icons.open_in_new, size: 16),
                            label: Text(context.l10n.activityOpenFolder),
                            onPressed: _loadedDir.isEmpty
                                ? null
                                : () => PeerBoltPlatformChannel.openFolder(_loadedDir),
                          ),
                        ],
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ),
        Expanded(
          child: _loading
              ? const Center(child: CircularProgressIndicator())
              : _entries.isEmpty
                  ? Center(
                      child: Padding(
                        padding: EdgeInsets.symmetric(horizontal: hPad, vertical: 24),
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Container(
                              width: 56,
                              height: 56,
                              decoration: BoxDecoration(
                                color: cs.surfaceContainerHigh,
                                borderRadius: BorderRadius.circular(16),
                              ),
                              child: Icon(
                                Icons.folder_copy_outlined,
                                size: 28,
                                color: cs.onSurfaceVariant,
                              ),
                            ),
                            const SizedBox(height: 12),
                            Text(
                              context.l10n.activityReceivedEmpty,
                              textAlign: TextAlign.center,
                              style: TextStyle(color: cs.onSurfaceVariant),
                            ),
                          ],
                        ),
                      ),
                    )
                  : LayoutBuilder(
                      builder: (listCtx, listConstraints) {
                        final listHPad = pbResponsiveHorizontalPadding(
                          listCtx,
                          maxContentWidth: 960,
                          minPadding: 14,
                          availableWidth: listConstraints.maxWidth,
                        );
                        final contentWidth = listConstraints.maxWidth - (listHPad * 2);
                        final useTwoColumns = contentWidth >= 760 &&
                            MediaQuery.textScalerOf(listCtx).scale(14) < 20;

                        if (useTwoColumns) {
                          final rowCount = (_entries.length + 1) ~/ 2;
                          return RefreshIndicator(
                            onRefresh: _loadFiles,
                            child: ListView.separated(
                              padding: EdgeInsets.fromLTRB(listHPad, 6, listHPad, 16),
                              itemCount: rowCount,
                              separatorBuilder: (_, __) => const SizedBox(height: 10),
                              itemBuilder: (ctx, rowIdx) {
                                final leftIdx = rowIdx * 2;
                                final rightIdx = leftIdx + 1;
                                return Row(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Expanded(child: buildEntryCard(ctx, _entries[leftIdx])),
                                    const SizedBox(width: 10),
                                    Expanded(
                                      child: rightIdx < _entries.length
                                          ? buildEntryCard(ctx, _entries[rightIdx])
                                          : const SizedBox.shrink(),
                                    ),
                                  ],
                                );
                              },
                            ),
                          );
                        }

                        return RefreshIndicator(
                          onRefresh: _loadFiles,
                          child: ListView.separated(
                            padding: EdgeInsets.fromLTRB(listHPad, 6, listHPad, 16),
                            itemCount: _entries.length,
                            separatorBuilder: (_, __) => const SizedBox(height: 8),
                            itemBuilder: (ctx, idx) => buildEntryCard(ctx, _entries[idx]),
                          ),
                        );
                      },
                    ),
        ),
      ],
    );
  }
}
