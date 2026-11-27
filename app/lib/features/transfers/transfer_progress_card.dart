// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../bridge_generated/models.dart';
import '../../core/engine_controller.dart';
import 'transfer_history_model.dart';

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
    final activeSession = ref.watch(
      progressTickProvider.select((val) {
        final tick = val.valueOrNull;
        if (tick == null) return null;
        if (tick.bytesTotal > 0) return tick.session;
        return !_isTerminalState(tick.state) ? tick.session : null;
      }),
    );
    final dismissedSession = ref.watch(dismissedSessionProvider);

    if (activeSession == null || activeSession == dismissedSession) {
      return const SizedBox.shrink();
    }

    return RepaintBoundary(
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
              SizedBox(height: 12),
              _ActivePathsRow(),
              SizedBox(height: 8),
              _ControlsRow(),
            ],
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
    final (session, tickState) = ref.watch(
      progressTickProvider.select(
        (t) => (t.valueOrNull?.session, t.valueOrNull?.state ?? FfiSessionState.streaming),
      ),
    );
    final outcome = session == null
        ? null
        : ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    final state = outcome?.state ?? tickState;

    final (IconData icon, Color color, String title) = switch (state) {
      FfiSessionState.completed => (Icons.check_circle, Colors.green, 'Transfer complete'),
      FfiSessionState.cancelled => (Icons.cancel_outlined, Colors.orange, 'Transfer cancelled'),
      FfiSessionState.failed => (Icons.error_outline, Colors.red, 'Transfer failed'),
      _ => (Icons.sync, Colors.blue, 'Transferring (${state.name})'),
    };

    return Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: [
        Row(
          children: [
            Icon(icon, color: color, size: 20),
            const SizedBox(width: 8),
            Text(
              title,
              style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 14),
            ),
          ],
        ),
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
                  ? 'Done'
                  : state == FfiSessionState.cancelled
                      ? 'Cancelled'
                      : 'Failed',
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
      progressTickProvider.select((t) => t.valueOrNull?.speedMBps ?? 0.0),
    );

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        color: Colors.blue.shade50,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: Colors.blue.shade200),
      ),
      child: Text(
        '${speedMBps.toStringAsFixed(1)} MB/s',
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
    final (session, rawFraction, tickState) = ref.watch(
      progressTickProvider.select(
        (t) => (
          t.valueOrNull?.session,
          t.valueOrNull?.fraction ?? 0.0,
          t.valueOrNull?.state ?? FfiSessionState.streaming,
        ),
      ),
    );
    final outcome = session == null
        ? null
        : ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    final state = outcome?.state ?? tickState;
    final fraction = state == FfiSessionState.completed ? 1.0 : rawFraction;

    if ((fraction - _lastFraction).abs() > 0.001) {
      _animation = Tween<double>(begin: _lastFraction, end: fraction).animate(_animController);
      _animController.forward(from: 0.0);
      _lastFraction = fraction;
    }

    final barColor = switch (state) {
      FfiSessionState.completed => Colors.green,
      FfiSessionState.cancelled => Colors.orange,
      FfiSessionState.failed => Colors.red,
      _ => Theme.of(context).colorScheme.primary,
    };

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
      progressTickProvider.select((t) {
        final tick = t.valueOrNull;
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
    final state = outcome?.state ?? tickState;

    final displayBytesDone = state == FfiSessionState.completed
        ? ((outcome != null && outcome.bytesTransferred > 0)
            ? outcome.bytesTransferred
            : (bytesTotal > 0 ? bytesTotal : bytesDone))
        : bytesDone;
    final displayBytesTotal = bytesTotal > 0
        ? bytesTotal
        : (state == FfiSessionState.completed ? displayBytesDone : 0);
    final displayFilesDone = state == FfiSessionState.completed
        ? ((outcome != null && outcome.filesTransferred > 0)
            ? outcome.filesTransferred
            : (filesTotal > 0 ? filesTotal : filesDone))
        : filesDone;
    final displayFilesTotal = filesTotal > 0
        ? filesTotal
        : (state == FfiSessionState.completed ? displayFilesDone : 0);

    final doneMB = (displayBytesDone / (1024 * 1024)).toStringAsFixed(1);
    final totalMB = (displayBytesTotal / (1024 * 1024)).toStringAsFixed(1);
    final sizeText = displayBytesTotal > 0 ? '$doneMB / $totalMB MB' : '$doneMB MB';
    final filesText = displayFilesTotal > 0
        ? ' ($displayFilesDone / $displayFilesTotal files)'
        : (displayFilesDone > 0 ? ' ($displayFilesDone files)' : '');
    final etaText = switch (state) {
      FfiSessionState.completed => (outcome != null && outcome.durationMs > 0)
          ? 'Avg ${outcome.avgSpeedMBps.toStringAsFixed(1)} · Peak ${outcome.peakSpeedMBps.toStringAsFixed(1)} MB/s · ${formatDurationMs(outcome.durationMs)}'
          : 'Completed',
      FfiSessionState.cancelled => 'Cancelled',
      FfiSessionState.failed => 'Failed',
      _ => eta == null ? 'calculating…' : '${eta ~/ 60}m ${eta % 60}s remaining',
    };

    return Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: [
        Text(
          '$sizeText$filesText',
          style: const TextStyle(fontSize: 12, color: Colors.grey),
        ),
        Text(
          etaText,
          style: const TextStyle(fontSize: 12, color: Colors.grey, fontStyle: FontStyle.italic),
        ),
      ],
    );
  }
}

class _ActivePathsRow extends ConsumerWidget {
  const _ActivePathsRow();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final paths = ref.watch(
      progressTickProvider.select((t) => t.valueOrNull?.paths ?? const <FfiPathStat>[]),
    );

    if (paths.isEmpty) return const SizedBox.shrink();

    return Wrap(
      spacing: 6,
      runSpacing: 4,
      children: paths.map((p) {
        return Chip(
          visualDensity: VisualDensity.compact,
          padding: EdgeInsets.zero,
          labelPadding: const EdgeInsets.symmetric(horizontal: 6),
          label: Text(
            '${p.class_.displayName} (${p.connections} conns, ${p.rttMs} ms)',
            style: const TextStyle(fontSize: 10, fontWeight: FontWeight.bold),
          ),
          backgroundColor: Colors.grey.shade100,
        );
      }).toList(),
    );
  }
}

class _ControlsRow extends ConsumerWidget {
  const _ControlsRow();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final (session, tickState) = ref.watch(
      progressTickProvider.select(
        (t) => (t.valueOrNull?.session ?? 0, t.valueOrNull?.state ?? FfiSessionState.streaming),
      ),
    );
    final outcome = ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    final state = outcome?.state ?? tickState;
    final engine = ref.read(engineServiceProvider);

    if (_isTerminalState(state)) {
      return Row(
        mainAxisAlignment: MainAxisAlignment.end,
        children: [
          TextButton(
            onPressed: () => ref.read(dismissedSessionProvider.notifier).state = session,
            child: const Text('Dismiss'),
          ),
        ],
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
                  deletePartial ? 'Cancel & Delete Transfer?' : 'Pause & Disconnect?',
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
              child: const Text('Keep Transferring'),
            ),
            FilledButton(
              style: FilledButton.styleFrom(
                backgroundColor: deletePartial ? Colors.red : Colors.orange.shade800,
              ),
              onPressed: () => Navigator.pop(ctx, true),
              child: Text(deletePartial ? 'Cancel & Delete' : 'Pause & Keep Partial'),
            ),
          ],
        ),
      );
      if (confirmed == true) {
        engine.cancelSession(session, deletePartial: deletePartial);
      }
    }

    return Row(
      mainAxisAlignment: MainAxisAlignment.end,
      children: [
        TextButton(
          onPressed: () => confirmStopTransfer(deletePartial: false),
          child: const Text('Pause / Disconnect', style: TextStyle(color: Colors.blueGrey)),
        ),
        const SizedBox(width: 8),
        TextButton(
          onPressed: () => confirmStopTransfer(deletePartial: true),
          child: const Text('Cancel & Delete', style: TextStyle(color: Colors.red)),
        ),
      ],
    );
  }
}
