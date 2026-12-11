import 'dart:async';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../l10n/l10n.dart';
import '../../bridge_generated/models.dart';
import '../../core/engine_controller.dart';
import 'transfer_history_model.dart';
import '../../core/speed_units.dart';
import '../../core/speed_timeline.dart';
import '../../core/link_intelligence.dart';

bool _isTerminalState(FfiSessionState state) =>
    state == FfiSessionState.completed ||
    state == FfiSessionState.cancelled ||
    state == FfiSessionState.failed;

/// Decoupled 10 Hz real-time transfer progress card (§9.2, §10.2).
///
/// Encapsulated inside `RepaintBoundary` and uses Riverpod `.select(...)` to isolate
/// 10 Hz UI repaints to strictly the progress bar, speed counter, and ETA widgets.
class TransferProgressCard extends ConsumerWidget {
  const TransferProgressCard({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final tickSession = ref.watch(
      progressTickProvider.select((tick) {
        if (tick == null) return null;
        if (tick.bytesTotal > 0) return tick.session;
        return !_isTerminalState(tick.state) ? tick.session : null;
      }),
    );
    final connSession = ref.watch(
      sessionConnectionProvider.select((conn) {
        if (conn == null || _isTerminalState(conn.state)) return null;
        return conn.session;
      }),
    );
    final activeSession = tickSession ?? connSession;
    final dismissedSession = ref.watch(dismissedSessionProvider);

    if (activeSession == null || activeSession == dismissedSession) {
      return const SizedBox.shrink();
    }

    return RepaintBoundary(
      child: Semantics(
        container: true,
        liveRegion: true,
        label: context.l10n.semanticsTransferProgressCard,
        child: Card(
          margin: const EdgeInsets.all(12),
          elevation: 3,
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
          child: const Padding(
            padding: EdgeInsets.all(16.0),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                _HeaderRow(),
                SizedBox(height: 12),
                _AnimatedProgressBar(),
                SizedBox(height: 8),
                _StatsRow(),
                _LiveSpeedSparkline(),
                _ConnectionDiagnosticBanner(),
                SizedBox(height: 12),
                _ActivePathsRow(),
                _SmartLinkHintBanner(),
                SizedBox(height: 8),
                _ControlsRow(),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _HeaderRow extends ConsumerWidget {
  const _HeaderRow();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final (tickSession, tickState) = ref.watch(
      progressTickProvider.select((t) => (t?.session, t?.state)),
    );
    final conn = ref.watch(sessionConnectionProvider);
    final session = tickSession ?? conn?.session;
    final outcome = session == null
        ? null
        : ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    final state = outcome?.state ?? tickState ?? conn?.state ?? FfiSessionState.streaming;
    final reconnectAttempts =
        (conn != null && conn.session == session) ? conn.reconnectAttempts : 0;

    final l10n = context.l10n;
    final (IconData icon, Color color, String title) = switch (state) {
      FfiSessionState.completed => (Icons.check_circle, Colors.green, l10n.transferCompleteTitle),
      FfiSessionState.cancelled => (Icons.cancel_outlined, Colors.orange, l10n.transferCancelledTitle),
      FfiSessionState.failed => (Icons.error_outline, Colors.red, l10n.transferFailedTitle),
      FfiSessionState.connecting => (Icons.wifi_find, Colors.blue, l10n.transferConnectingTitle),
      FfiSessionState.handshaking => (Icons.lock_outline, Colors.blue, l10n.transferHandshakingTitle),
      FfiSessionState.waitingForSas => (Icons.verified_user_outlined, Colors.indigo, l10n.transferVerifyingSasTitle),
      FfiSessionState.waitingForAccept => (
        Icons.hourglass_top,
        Colors.amber.shade800,
        (session != null && ref.read(engineServiceProvider).isReceiveSession(session))
            ? l10n.transferWaitingYourApproval
            : l10n.transferWaitingReceiver,
      ),
      FfiSessionState.manifest => (Icons.list_alt, Colors.blue, l10n.transferPreparingFiles),
      FfiSessionState.reconnecting => (
          Icons.refresh,
          Colors.amber.shade800,
          reconnectAttempts > 0
              ? l10n.transferReconnectingAttempt(reconnectAttempts)
              : l10n.transferReconnectingTitle,
        ),
      FfiSessionState.verifying => (Icons.verified_outlined, Colors.teal, l10n.transferVerifyingIntegrity),
      FfiSessionState.paused => (Icons.pause_circle_outline, Colors.blueGrey, l10n.transferPausedTitle),
      FfiSessionState.streaming => (Icons.sync, Colors.blue, l10n.transferStreamingTitle),
    };

    return Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: [
        Expanded(
          child: Semantics(
            header: true,
            child: Row(
              children: [
                Icon(icon, color: color, size: 20),
                const SizedBox(width: 8),
                Flexible(
                  child: Text(
                    title,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 14),
                  ),
                ),
              ],
            ),
          ),
        ),
        const SizedBox(width: 8),
        if (_isTerminalState(state))
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            decoration: BoxDecoration(
              color: color.withValues(alpha: 0.12),
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: color.withValues(alpha: 0.4)),
            ),
            child: Text(
              state == FfiSessionState.completed
                  ? l10n.transferBadgeDone
                  : state == FfiSessionState.cancelled
                      ? l10n.transferBadgeCancelled
                      : l10n.transferBadgeFailed,
              style: TextStyle(
                fontWeight: FontWeight.bold,
                fontSize: 12,
                color: color,
              ),
            ),
          )
        else
          const _SpeedBadge(),
      ],
    );
  }
}

class _SpeedBadge extends ConsumerWidget {
  const _SpeedBadge();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final speedMBps = ref.watch(
      progressTickProvider.select((t) => t?.speedMBps ?? 0.0),
    );
    final speedUnit = ref.watch(
      appSettingsProvider.select((s) => s.speedUnit),
    );

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        color: Colors.blue.shade50,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: Colors.blue.shade200),
      ),
      child: Text(
        formatSpeedFromMBps(speedMBps, speedUnit),
        style: TextStyle(
          fontWeight: FontWeight.bold,
          fontSize: 12,
          color: Colors.blue.shade900,
        ),
      ),
    );
  }
}

class _AnimatedProgressBar extends ConsumerStatefulWidget {
  const _AnimatedProgressBar();

  @override
  ConsumerState<_AnimatedProgressBar> createState() => _AnimatedProgressBarState();
}

class _AnimatedProgressBarState extends ConsumerState<_AnimatedProgressBar>
    with SingleTickerProviderStateMixin {
  late final AnimationController _animController;
  late Animation<double> _animation;
  double _lastFraction = 0.0;

  @override
  void initState() {
    super.initState();
    _animController = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 100),
    );
    _animation = Tween<double>(begin: 0.0, end: 0.0).animate(_animController);
  }

  @override
  void dispose() {
    _animController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final (tickSession, rawFraction, tickBytesTotal, tickState) = ref.watch(
      progressTickProvider.select(
        (t) => (
          t?.session,
          t?.fraction ?? 0.0,
          t?.bytesTotal ?? 0,
          t?.state,
        ),
      ),
    );
    final conn = ref.watch(sessionConnectionProvider);
    final session = tickSession ?? conn?.session;
    final outcome = session == null
        ? null
        : ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    final state = outcome?.state ?? tickState ?? conn?.state ?? FfiSessionState.streaming;
    final fraction = state == FfiSessionState.completed ? 1.0 : rawFraction;
    final isIndeterminate = tickBytesTotal == 0 &&
        (state == FfiSessionState.connecting ||
            state == FfiSessionState.handshaking ||
            state == FfiSessionState.waitingForAccept ||
            state == FfiSessionState.reconnecting);

    if ((fraction - _lastFraction).abs() > 0.001) {
      _animation = Tween<double>(begin: _lastFraction, end: fraction).animate(_animController);
      _animController.forward(from: 0.0);
      _lastFraction = fraction;
    }

    final barColor = switch (state) {
      FfiSessionState.completed => Colors.green,
      FfiSessionState.cancelled => Colors.orange,
      FfiSessionState.failed => Colors.red,
      FfiSessionState.reconnecting => Colors.amber.shade700,
      _ => Theme.of(context).colorScheme.primary,
    };

    if (isIndeterminate) {
      return ClipRRect(
        borderRadius: BorderRadius.circular(8),
        child: LinearProgressIndicator(
          minHeight: 10,
          backgroundColor: Colors.grey.shade200,
          valueColor: AlwaysStoppedAnimation<Color>(barColor),
        ),
      );
    }

    return AnimatedBuilder(
      animation: _animation,
      builder: (ctx, _) {
        return ClipRRect(
          borderRadius: BorderRadius.circular(8),
          child: LinearProgressIndicator(
            value: _animation.value,
            minHeight: 10,
            backgroundColor: Colors.grey.shade200,
            valueColor: AlwaysStoppedAnimation<Color>(barColor),
          ),
        );
      },
    );
  }
}

class _StatsRow extends ConsumerWidget {
  const _StatsRow();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final (session, bytesDone, bytesTotal, filesDone, filesTotal, eta, tickState) = ref.watch(
      progressTickProvider.select((tick) {
        return (
          tick?.session,
          tick?.bytesDone ?? 0,
          tick?.bytesTotal ?? 0,
          tick?.filesDone ?? 0,
          tick?.filesTotal ?? 0,
          tick?.etaSeconds,
          tick?.state ?? FfiSessionState.streaming,
        );
      }),
    );
    final outcome = session == null
        ? null
        : ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    final speedUnit = ref.watch(
      appSettingsProvider.select((s) => s.speedUnit),
    );
    final state = outcome?.state ?? tickState;

    final displayBytesDone = state == FfiSessionState.completed
        ? (outcome != null
            ? outcome.bytesTransferred
            : (bytesTotal > 0 ? bytesTotal : bytesDone))
        : bytesDone;
    final displayBytesTotal = bytesTotal > 0
        ? bytesTotal
        : (state == FfiSessionState.completed ? displayBytesDone : 0);
    final displayFilesDone = state == FfiSessionState.completed
        ? (outcome != null
            ? outcome.filesTransferred
            : (filesTotal > 0 ? filesTotal : filesDone))
        : filesDone;
    final displayFilesTotal = filesTotal > 0
        ? filesTotal
        : (state == FfiSessionState.completed ? displayFilesDone : 0);

    final sizeText = displayBytesTotal > 0
        ? '${formatTransferBytes(displayBytesDone)} / ${formatTransferBytes(displayBytesTotal)}'
        : formatTransferBytes(displayBytesDone);
    final filesText = displayFilesTotal > 0
        ? ' ($displayFilesDone / $displayFilesTotal ${displayFilesTotal == 1 ? 'file' : 'files'})'
        : (displayFilesDone > 0
            ? ' ($displayFilesDone ${displayFilesDone == 1 ? 'file' : 'files'})'
            : '');
    final etaText = switch (state) {
      FfiSessionState.completed => (outcome != null && outcome.durationMs > 0)
          ? 'Avg ${formatSpeedValueFromMBps(outcome.avgSpeedMBps, speedUnit)} · Peak ${formatSpeedFromMBps(outcome.peakSpeedMBps, speedUnit)} · ${formatDurationMs(outcome.durationMs)}'
          : 'Completed',
      FfiSessionState.cancelled => 'Cancelled',
      FfiSessionState.failed => 'Failed',
      _ => eta == null ? 'calculating…' : '${eta ~/ 60}m ${eta % 60}s remaining',
    };

    final skippedSymlinks =
        state == FfiSessionState.completed ? (outcome?.skippedSymlinks ?? 0) : 0;
    final footerRow = Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: [
        Flexible(
          child: Text(
            '$sizeText$filesText',
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(fontSize: 12, color: Colors.grey),
          ),
        ),
        const SizedBox(width: 8),
        Flexible(
          child: Text(
            etaText,
            textAlign: TextAlign.end,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(fontSize: 12, color: Colors.grey, fontStyle: FontStyle.italic),
          ),
        ),
      ],
    );
    if (skippedSymlinks <= 0) {
      return footerRow;
    }
    final symlinkLabel = skippedSymlinks == 1
        ? '1 symlink skipped'
        : '$skippedSymlinks symlinks skipped';
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        footerRow,
        const SizedBox(height: 4),
        Row(
          children: [
            Icon(Icons.link_off, size: 13, color: Colors.amber.shade800),
            const SizedBox(width: 4),
            Text(
              symlinkLabel,
              style: TextStyle(
                fontSize: 11,
                color: Colors.amber.shade900,
                fontWeight: FontWeight.w500,
              ),
            ),
          ],
        ),
      ],
    );
  }
}

class _ConnectionDiagnosticBanner extends ConsumerStatefulWidget {
  const _ConnectionDiagnosticBanner();

  @override
  ConsumerState<_ConnectionDiagnosticBanner> createState() =>
      _ConnectionDiagnosticBannerState();
}

class _ConnectionDiagnosticBannerState
    extends ConsumerState<_ConnectionDiagnosticBanner> {
  Timer? _stallTimer;

  void _syncTimer(SessionConnectionStatus? status) {
    final shouldTick = status != null && status.isPreConnectionStallCandidate;
    if (shouldTick && _stallTimer == null) {
      _stallTimer = Timer.periodic(const Duration(seconds: 1), (_) {
        if (mounted) setState(() {});
      });
    } else if (!shouldTick && _stallTimer != null) {
      _stallTimer?.cancel();
      _stallTimer = null;
    }
  }

  @override
  void dispose() {
    _stallTimer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final status = ref.watch(sessionConnectionProvider);
    _syncTimer(status);

    final hint = buildStallDiagnosticHint(status);
    if (hint == null) return const SizedBox.shrink();

    final isReconnecting = status?.isReconnecting == true;
    final bgColor = isReconnecting
        ? Colors.amber.shade50
        : Colors.orange.shade50;
    final borderColor = isReconnecting
        ? Colors.amber.shade300
        : Colors.orange.shade300;
    final iconColor = isReconnecting
        ? Colors.amber.shade900
        : Colors.orange.shade900;

    return Container(
      margin: const EdgeInsets.only(top: 10),
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      decoration: BoxDecoration(
        color: bgColor,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: borderColor),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(
            isReconnecting ? Icons.sync_problem : Icons.info_outline,
            size: 16,
            color: iconColor,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              hint,
              style: TextStyle(fontSize: 12, color: iconColor),
            ),
          ),
        ],
      ),
    );
  }
}

class _ActivePathsRow extends ConsumerWidget {
  const _ActivePathsRow();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final paths = ref.watch(
      progressTickProvider.select((t) => t?.paths ?? const <FfiPathStat>[]),
    );
    final wifi = ref.watch(liveWifiTelemetryProvider).valueOrNull ??
        ref.read(engineServiceProvider).latestWifiTelemetry;

    if (paths.isEmpty && wifi == null) return const SizedBox.shrink();

    final colorScheme = Theme.of(context).colorScheme;
    final chips = <Widget>[];

    for (final p in paths) {
      final linkLabel = formatLinkClassLabel(p);
      final topology = describePathTopology(p, wifi: wifi);
      chips.add(
        Chip(
          visualDensity: VisualDensity.compact,
          padding: EdgeInsets.zero,
          labelPadding: const EdgeInsets.symmetric(horizontal: 6),
          label: Text(
            '$linkLabel · $topology (${p.connections} TCP, ${p.rttMs} ms)',
            style: const TextStyle(fontSize: 10, fontWeight: FontWeight.bold),
          ),
          backgroundColor: colorScheme.surfaceContainerHighest,
        ),
      );
    }

    if (wifi != null) {
      final radio = wifi.radioSummary;
      if (radio != null) {
        chips.add(
          Chip(
            visualDensity: VisualDensity.compact,
            padding: EdgeInsets.zero,
            labelPadding: const EdgeInsets.symmetric(horizontal: 6),
            label: Text(
              wifi.interfaceName != null && wifi.interfaceName!.isNotEmpty
                  ? '${wifi.interfaceName} · $radio'
                  : radio,
              style: const TextStyle(fontSize: 10, fontWeight: FontWeight.w600),
            ),
            backgroundColor: colorScheme.secondaryContainer,
          ),
        );
      }
      if (wifi.rssiDbm != null) {
        final weak = wifi.rssiDbm! < -70;
        chips.add(
          Chip(
            visualDensity: VisualDensity.compact,
            padding: EdgeInsets.zero,
            labelPadding: const EdgeInsets.symmetric(horizontal: 6),
            label: Text(
              wifi.linkSpeedMbps != null
                  ? '${wifi.rssiDbm} dBm · ${wifi.linkSpeedMbps} Mbps PHY'
                  : '${wifi.rssiDbm} dBm',
              style: TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.w600,
                color: weak ? Colors.orange.shade900 : null,
              ),
            ),
            backgroundColor:
                weak ? Colors.orange.shade50 : colorScheme.surfaceContainerHigh,
          ),
        );
      }
    }

    return Wrap(
      spacing: 6,
      runSpacing: 4,
      children: chips,
    );
  }
}

class _SmartLinkHintBanner extends ConsumerWidget {
  const _SmartLinkHintBanner();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final (paths, speedMBps, state) = ref.watch(
      progressTickProvider.select(
        (t) => (
          t?.paths ?? const <FfiPathStat>[],
          t?.speedMBps,
          t?.state ?? FfiSessionState.streaming,
        ),
      ),
    );
    if (state != FfiSessionState.streaming) return const SizedBox.shrink();

    final wifi = ref.watch(liveWifiTelemetryProvider).valueOrNull ??
        ref.read(engineServiceProvider).latestWifiTelemetry;
    final hint = evaluateSmartLinkHint(
      paths: paths,
      wifi: wifi,
      currentSpeedMBps: speedMBps,
    );
    if (hint == null) return const SizedBox.shrink();

    final isWarn = hint.severity == SmartLinkHintSeverity.warning;
    final bg = isWarn ? Colors.amber.shade50 : Colors.blue.shade50;
    final border = isWarn ? Colors.amber.shade300 : Colors.blue.shade200;
    final fg = isWarn ? Colors.amber.shade900 : Colors.blue.shade900;

    return Container(
      margin: const EdgeInsets.only(top: 6),
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: border),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(
            isWarn ? Icons.wifi_tethering_error_rounded : Icons.tips_and_updates_outlined,
            size: 15,
            color: fg,
          ),
          const SizedBox(width: 6),
          Expanded(
            child: Text(
              hint.message,
              style: TextStyle(fontSize: 11.5, color: fg),
            ),
          ),
        ],
      ),
    );
  }
}

class _ControlsRow extends ConsumerWidget {
  const _ControlsRow();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final (session, tickState) = ref.watch(
      progressTickProvider.select(
        (t) => (t?.session ?? 0, t?.state ?? FfiSessionState.streaming),
      ),
    );
    final outcome = ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    final state = outcome?.state ?? tickState;
    final engine = ref.read(engineServiceProvider);

    final l10n = context.l10n;
    if (_isTerminalState(state)) {
      return SizedBox(
        width: double.infinity,
        child: Wrap(
          alignment: WrapAlignment.end,
          children: [
            TextButton(
              onPressed: () => ref.read(dismissedSessionProvider.notifier).state = session,
              child: Text(l10n.actionDismiss),
            ),
          ],
        ),
      );
    }

    Future<void> confirmStopTransfer({required bool deletePartial}) async {
      final confirmed = await showDialog<bool>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Row(
            children: [
              Icon(
                deletePartial ? Icons.delete_forever_outlined : Icons.pause_circle_outline,
                color: deletePartial ? Colors.red : Colors.orange,
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  deletePartial
                      ? l10n.transferCancelDeleteDialogTitle
                      : l10n.transferPauseDialogTitle,
                ),
              ),
            ],
          ),
          content: Text(
            deletePartial
                ? 'Stop this transfer immediately and delete any partial files to free allocated disk space. Progress cannot be resumed.'
                : 'Disconnect this transfer now and keep partial progress on disk so re-sending the same file resumes where it left off.',
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(ctx, false),
              child: Text(l10n.transferKeepTransferring),
            ),
            FilledButton(
              style: FilledButton.styleFrom(
                backgroundColor: deletePartial ? Colors.red : Colors.orange.shade800,
              ),
              onPressed: () => Navigator.pop(ctx, true),
              child: Text(
                deletePartial
                    ? l10n.transferCancelDelete
                    : l10n.transferPauseKeepPartial,
              ),
            ),
          ],
        ),
      );
      if (confirmed == true) {
        engine.cancelSession(session, deletePartial: deletePartial);
      }
    }

    return SizedBox(
      width: double.infinity,
      child: Wrap(
        alignment: WrapAlignment.end,
        spacing: 8,
        runSpacing: 4,
        children: [
          TextButton(
            onPressed: () => confirmStopTransfer(deletePartial: false),
            child: Text(l10n.transferPauseDisconnect, style: const TextStyle(color: Colors.blueGrey)),
          ),
          TextButton(
            onPressed: () => confirmStopTransfer(deletePartial: true),
            child: Text(l10n.transferCancelDelete, style: const TextStyle(color: Colors.red)),
          ),
        ],
      ),
    );
  }
}


class _LiveSpeedSparkline extends ConsumerWidget {
  const _LiveSpeedSparkline();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final session = ref.watch(progressTickProvider.select((t) => t?.session));
    if (session == null) return const SizedBox.shrink();

    final timelineEvt = ref.watch(liveSpeedTimelineProvider).valueOrNull;
    final samples = (timelineEvt != null && timelineEvt.session == session)
        ? timelineEvt.samples
        : ref.read(engineServiceProvider).liveTimelineForSession(session);
    if (samples.length < 2) return const SizedBox.shrink();

    final speedUnit = ref.watch(appSettingsProvider.select((s) => s.speedUnit));
    return Padding(
      padding: const EdgeInsets.only(top: 8),
      child: SpeedSparklineChart(
        samples: samples,
        speedUnit: speedUnit,
        height: 48,
      ),
    );
  }
}
