// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'dart:io';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../l10n/l10n.dart';
import '../../bridge_generated/models.dart';
import '../../core/app_theme.dart';
import '../../core/engine_controller.dart';
import '../../native_channels/platform_channels.dart';
import 'send_receive_sheets.dart';
import 'transfer_history_model.dart';
import '../../core/speed_units.dart';
import '../../core/speed_timeline.dart';
import '../../core/link_intelligence.dart';

bool _isTerminalState(FfiSessionState state) =>
    state == FfiSessionState.completed ||
    state == FfiSessionState.cancelled ||
    state == FfiSessionState.failed;

FfiSessionState _resolveEffectiveState({
  required int? session,
  required SessionOutcome? outcome,
  required int? tickSession,
  required FfiSessionState? tickState,
  required SessionConnectionStatus? conn,
}) {
  if (outcome != null && _isTerminalState(outcome.state)) {
    return outcome.state;
  }
  final connState = (conn != null && conn.session == session) ? conn.state : null;
  if (connState != null && _isTerminalState(connState)) {
    return connState;
  }
  final matchingTickState = (tickSession == session) ? tickState : null;
  return outcome?.state ?? matchingTickState ?? connState ?? FfiSessionState.streaming;
}

/// Decoupled 10 Hz real-time transfer progress card (§9.2, §10.2).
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
    final activeOutcome = activeSession == null
        ? null
        : ref.watch(sessionOutcomesProvider.select((m) => m[activeSession]));
    final activeConn = ref.watch(sessionConnectionProvider);
    final activeTickBytes = ref.watch(
      progressTickProvider.select(
        (t) => (t != null && t.session == activeSession) ? t.bytesTotal : 0,
      ),
    );

    if (activeSession == null || activeSession == dismissedSession) {
      return const SizedBox.shrink();
    }
    final engine = ref.read(engineServiceProvider);
    if (engine.isDeclinedSession(activeSession)) {
      return const SizedBox.shrink();
    }
    final isTerminalOutcome = activeOutcome != null && _isTerminalState(activeOutcome.state);
    final isTerminalConn = activeConn != null &&
        activeConn.session == activeSession &&
        _isTerminalState(activeConn.state);
    if (engine.isPairingSession(activeSession) && (isTerminalOutcome || isTerminalConn)) {
      return const SizedBox.shrink();
    }
    if (activeTickBytes == 0 &&
        (isTerminalOutcome || isTerminalConn) &&
        activeOutcome?.state != FfiSessionState.completed) {
      return const SizedBox.shrink();
    }

    final pb = context.pbColors;
    final cs = Theme.of(context).colorScheme;
    final activeState = _resolveEffectiveState(
      session: activeSession,
      outcome: activeOutcome,
      tickSession: tickSession,
      tickState: null,
      conn: activeConn,
    );
    final accentColor = switch (activeState) {
      FfiSessionState.completed => pb.success,
      FfiSessionState.cancelled => pb.warning,
      FfiSessionState.failed => cs.error,
      FfiSessionState.reconnecting => pb.warning,
      _ => cs.primary,
    };

    return RepaintBoundary(
      child: Semantics(
        container: true,
        liveRegion: true,
        label: context.l10n.semanticsTransferProgressCard,
        child: Align(
          alignment: Alignment.bottomCenter,
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 960),
            child: Container(
              margin: const EdgeInsets.fromLTRB(12, 8, 12, 12),
              decoration: BoxDecoration(
                color: pb.cardSurface,
                borderRadius: BorderRadius.circular(18),
                border: Border.all(
                  color: accentColor.withValues(alpha: 0.35),
                  width: 1.2,
                ),
                boxShadow: [
                  BoxShadow(
                    blurRadius: 18,
                    offset: const Offset(0, 6),
                    color: Colors.black.withValues(
                      alpha: Theme.of(context).brightness == Brightness.dark ? 0.32 : 0.08,
                    ),
                  ),
                ],
              ),
              clipBehavior: Clip.antiAlias,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Container(height: 3, color: accentColor),
                  const Padding(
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
                        _FailureRemedyBanner(),
                        SizedBox(height: 12),
                        _ActivePathsRow(),
                        _SmartLinkHintBanner(),
                        SizedBox(height: 8),
                        _ControlsRow(),
                      ],
                    ),
                  ),
                ],
              ),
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
    final state = _resolveEffectiveState(
      session: session,
      outcome: outcome,
      tickSession: tickSession,
      tickState: tickState,
      conn: conn,
    );
    final reconnectAttempts =
        (conn != null && conn.session == session) ? conn.reconnectAttempts : 0;

    final engine = ref.read(engineServiceProvider);
    final l10n = context.l10n;
    final isRecv = session != null && engine.isReceiveSession(session);
    final peerName = session != null ? engine.peerNameForSession(session) : null;
    final policyRaw = (session != null && isRecv && !engine.isClipboardSession(session))
        ? engine.collisionPolicyForSession(session)
        : null;
    final policyLabel = switch (policyRaw) {
      'autoRename' => l10n.offerPolicyAutoRename,
      'overwrite' => l10n.offerPolicyOverwrite,
      'skip' => l10n.offerPolicySkip,
      _ => null,
    };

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
          isRecv ? l10n.transferWaitingYourApproval : l10n.transferWaitingReceiver,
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

    final subtitleParts = <String>[];
    if (peerName != null && peerName.isNotEmpty) {
      subtitleParts.add(
        isRecv ? l10n.transferReceivingFrom(peerName) : l10n.transferSendingTo(peerName),
      );
    }
    if (policyLabel != null) {
      subtitleParts.add(policyLabel);
    }

    return Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Expanded(
          child: Semantics(
            header: true,
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Padding(
                  padding: const EdgeInsets.only(top: 1),
                  child: Icon(icon, color: color, size: 20),
                ),
                const SizedBox(width: 8),
                Flexible(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        title,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 14),
                      ),
                      if (subtitleParts.isNotEmpty)
                        Text(
                          subtitleParts.join(' · '),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 11.5,
                            color: Theme.of(context).colorScheme.onSurfaceVariant,
                          ),
                        ),
                    ],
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
              color: color.withValues(alpha: 0.14),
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
        else if (state == FfiSessionState.verifying)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            decoration: BoxDecoration(
              color: Colors.teal.withValues(alpha: 0.14),
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: Colors.teal.withValues(alpha: 0.4)),
            ),
            child: Text(
              l10n.transferBadgeFinalizing,
              style: const TextStyle(
                fontWeight: FontWeight.bold,
                fontSize: 12,
                color: Colors.teal,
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
    final cs = Theme.of(context).colorScheme;

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: cs.primaryContainer,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: cs.primary.withValues(alpha: 0.25)),
      ),
      child: Text(
        formatSpeedFromMBps(speedMBps, speedUnit),
        style: TextStyle(
          fontWeight: FontWeight.w700,
          fontSize: 12,
          color: cs.onPrimaryContainer,
          fontFeatures: const [FontFeature.tabularFigures()],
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
    final state = _resolveEffectiveState(
      session: session,
      outcome: outcome,
      tickSession: tickSession,
      tickState: tickState,
      conn: conn,
    );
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

    final cs = Theme.of(context).colorScheme;
    final pb = context.pbColors;
    final barColor = switch (state) {
      FfiSessionState.completed => pb.success,
      FfiSessionState.cancelled => pb.warning,
      FfiSessionState.failed => cs.error,
      FfiSessionState.reconnecting => pb.warning,
      _ => cs.primary,
    };
    final trackColor = cs.surfaceContainerHighest;

    if (isIndeterminate) {
      return ClipRRect(
        borderRadius: BorderRadius.circular(8),
        child: LinearProgressIndicator(
          minHeight: 10,
          backgroundColor: trackColor,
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
            backgroundColor: trackColor,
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
    final (tickSession, bytesDone, bytesTotal, filesDone, filesTotal, eta, tickState) = ref.watch(
      progressTickProvider.select((tick) {
        return (
          tick?.session,
          tick?.bytesDone ?? 0,
          tick?.bytesTotal ?? 0,
          tick?.filesDone ?? 0,
          tick?.filesTotal ?? 0,
          tick?.etaSeconds,
          tick?.state,
        );
      }),
    );
    final conn = ref.watch(sessionConnectionProvider);
    final session = tickSession ?? conn?.session;
    final outcome = session == null
        ? null
        : ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    final speedUnit = ref.watch(
      appSettingsProvider.select((s) => s.speedUnit),
    );
    final state = _resolveEffectiveState(
      session: session,
      outcome: outcome,
      tickSession: tickSession,
      tickState: tickState,
      conn: conn,
    );
    final l10n = context.l10n;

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
        ? '${formatTransferBytes(displayBytesDone, unit: speedUnit)} / ${formatTransferBytes(displayBytesTotal, unit: speedUnit)}'
        : formatTransferBytes(displayBytesDone, unit: speedUnit);
    final filesText = displayFilesTotal > 0
        ? ' (${l10n.transferFilesProgress(displayFilesDone, displayFilesTotal)})'
        : (displayFilesDone > 0 ? ' (${l10n.transferFilesDoneOnly(displayFilesDone)})' : '');
    final etaText = switch (state) {
      FfiSessionState.completed => (outcome != null && outcome.durationMs > 0)
          ? l10n.transferStatsSummary(
              formatSpeedValueFromMBps(outcome.avgSpeedMBps, speedUnit),
              formatSpeedFromMBps(outcome.peakSpeedMBps, speedUnit),
              formatDurationMs(outcome.durationMs),
            )
          : l10n.transferStatsCompleted,
      FfiSessionState.verifying => l10n.transferVerifyingIntegrity,
      FfiSessionState.cancelled => l10n.transferStatsCancelled,
      FfiSessionState.failed => l10n.transferStatsFailed,
      _ => eta == null
          ? l10n.transferStatsCalculating
          : l10n.transferStatsEtaRemaining(eta ~/ 60, eta % 60),
    };

    final mutedColor = Theme.of(context).colorScheme.onSurfaceVariant;
    final skippedSymlinks =
        state == FfiSessionState.completed ? (outcome?.skippedSymlinks ?? 0) : 0;
    final footerRow = Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: [
        Flexible(
          child: Text(
            '$sizeText$filesText',
            overflow: TextOverflow.ellipsis,
            style: TextStyle(fontSize: 12, color: mutedColor),
          ),
        ),
        const SizedBox(width: 8),
        Flexible(
          child: Text(
            etaText,
            textAlign: TextAlign.end,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(fontSize: 12, color: mutedColor, fontStyle: FontStyle.italic),
          ),
        ),
      ],
    );
    if (skippedSymlinks <= 0) {
      return footerRow;
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        footerRow,
        const SizedBox(height: 4),
        Row(
          children: [
            Icon(Icons.link_off, size: 13, color: Colors.amber.shade700),
            const SizedBox(width: 4),
            Text(
              l10n.transferSymlinksSkipped(skippedSymlinks),
              style: TextStyle(
                fontSize: 11,
                color: Colors.amber.shade800,
                fontWeight: FontWeight.w500,
              ),
            ),
          ],
        ),
      ],
    );
  }
}

class _FailureRemedyBanner extends ConsumerWidget {
  const _FailureRemedyBanner();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final tickSession = ref.watch(progressTickProvider.select((t) => t?.session));
    final conn = ref.watch(sessionConnectionProvider);
    final session = tickSession ?? conn?.session;
    if (session == null) return const SizedBox.shrink();
    final outcome = ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    if (outcome?.state != FfiSessionState.failed) return const SizedBox.shrink();

    final err = ref.read(engineServiceProvider).errorForSession(session);
    if (err == null) return const SizedBox.shrink();
    final remedy = mapWireErrorToUserRemedy(err, l10n: context.l10n);
    final cs = Theme.of(context).colorScheme;

    return Container(
      margin: const EdgeInsets.only(top: 8),
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      decoration: BoxDecoration(
        color: cs.errorContainer.withValues(alpha: 0.7),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: cs.error.withValues(alpha: 0.35)),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(Icons.error_outline, size: 16, color: cs.onErrorContainer),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              remedy.shortExplanation,
              style: TextStyle(fontSize: 12, color: cs.onErrorContainer),
            ),
          ),
        ],
      ),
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
    final accent = isReconnecting ? Colors.amber.shade700 : Colors.orange.shade700;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final bgColor = accent.withValues(alpha: isDark ? 0.18 : 0.10);
    final borderColor = accent.withValues(alpha: 0.45);
    final fgColor = isDark ? Colors.amber.shade200 : Colors.orange.shade900;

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
            color: fgColor,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              hint,
              style: TextStyle(fontSize: 12, color: fgColor),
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
    final isDark = Theme.of(context).brightness == Brightness.dark;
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
                color: weak
                    ? (isDark ? Colors.orange.shade200 : Colors.orange.shade900)
                    : null,
              ),
            ),
            backgroundColor: weak
                ? Colors.orange.withValues(alpha: isDark ? 0.22 : 0.12)
                : colorScheme.surfaceContainerHigh,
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
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final accent = isWarn ? Colors.amber.shade700 : Theme.of(context).colorScheme.primary;
    final bg = accent.withValues(alpha: isDark ? 0.18 : 0.10);
    final border = accent.withValues(alpha: 0.4);
    final fg = isWarn
        ? (isDark ? Colors.amber.shade200 : Colors.amber.shade900)
        : (isDark ? Theme.of(context).colorScheme.primaryContainer : Theme.of(context).colorScheme.primary);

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
    final (tickSession, tickState, tickBytesDone) = ref.watch(
      progressTickProvider.select(
        (t) => (t?.session, t?.state, t?.bytesDone ?? 0),
      ),
    );
    final conn = ref.watch(sessionConnectionProvider);
    final session = tickSession ?? conn?.session ?? 0;
    final outcome = ref.watch(sessionOutcomesProvider.select((m) => m[session]));
    final state = _resolveEffectiveState(
      session: session,
      outcome: outcome,
      tickSession: tickSession,
      tickState: tickState,
      conn: conn,
    );
    final engine = ref.read(engineServiceProvider);
    final l10n = context.l10n;
    final isRecv = session > 0 && engine.isReceiveSession(session);

    if (_isTerminalState(state)) {
      final actions = <Widget>[];
      if (state == FfiSessionState.completed && isRecv) {
        final qtMap = ref.watch(recentQuickTextsProvider).valueOrNull;
        final mediaMap = ref.watch(recentClipboardMediaProvider).valueOrNull;
        final qt = qtMap?[session] ?? engine.recentQuickTextForSession(session);
        final media = mediaMap?[session] ?? engine.recentClipboardMediaForSession(session);
        if (qt != null) {
          if (!qt.autoCopied) {
            actions.add(
              FilledButton.tonalIcon(
                icon: const Icon(Icons.copy_rounded, size: 16),
                label: Text(l10n.quickTextCopyAction),
                onPressed: () async {
                  await Clipboard.setData(ClipboardData(text: qt.text));
                  if (context.mounted) {
                    ScaffoldMessenger.of(context).showSnackBar(
                      SnackBar(content: Text(l10n.quickTextCopied)),
                    );
                  }
                },
              ),
            );
          }
          if (qt.urls.isNotEmpty) {
            actions.add(
              OutlinedButton.icon(
                icon: const Icon(Icons.open_in_new_rounded, size: 16),
                label: Text(l10n.quickTextOpenLink),
                onPressed: () {
                  unawaited(PeerBoltPlatformChannel.openUrl(qt.urls.first));
                },
              ),
            );
          }
        } else if (media != null) {
          final savedMap = ref.watch(savedClipboardPathsProvider).valueOrNull;
          final savedPath = savedMap?[session] ?? engine.savedClipboardPathForSession(session);
          final isSaved = savedPath != null;
          final activePath = savedPath ?? media.filePath;
          if (media.isImage) {
            actions.add(
              FilledButton.tonalIcon(
                icon: const Icon(Icons.copy_rounded, size: 16),
                label: Text(l10n.clipboardImageCopyAction),
                onPressed: () async {
                  final ok = await engine.copyClipboardImageForSession(session, activePath);
                  if (context.mounted) {
                    ScaffoldMessenger.of(context).showSnackBar(
                      SnackBar(
                        content: Text(
                          ok ? l10n.clipboardImageCopiedSnack : l10n.clipboardImageCopyFailed,
                        ),
                        backgroundColor: ok ? null : Colors.red,
                      ),
                    );
                  }
                },
              ),
            );
          }
          if (media.isImage || !isSaved) {
            actions.add(
              FilledButton.icon(
                icon: Icon(
                  isSaved ? Icons.check_rounded : Icons.download_rounded,
                  size: 16,
                ),
                label: Text(isSaved ? l10n.clipboardMediaSavedBadge : l10n.actionSave),
                onPressed: isSaved
                    ? null
                    : () async {
                        try {
                          final saved = await engine.saveStagedClipboardFileToDownloads(
                            sourcePath: media.filePath,
                            preferredFileName: media.fileName,
                            session: session,
                          );
                          if (context.mounted) {
                            ScaffoldMessenger.of(context).showSnackBar(
                              SnackBar(
                                content: Text(
                                  l10n.clipboardMediaSavedTo(
                                    saved.split(Platform.pathSeparator).last,
                                  ),
                                ),
                              ),
                            );
                          }
                        } catch (e) {
                          if (context.mounted) {
                            ScaffoldMessenger.of(context).showSnackBar(
                              SnackBar(
                                content: Text(
                                  l10n.clipboardMediaSaveFailed(
                                    formatUserFacingError(e, l10n: l10n),
                                  ),
                                ),
                                backgroundColor: Colors.red,
                              ),
                            );
                          }
                        }
                      },
              ),
            );
          }
          actions.add(
            OutlinedButton.icon(
              icon: Icon(
                media.itemCount > 1
                    ? Icons.folder_open_rounded
                    : Icons.open_in_new_rounded,
                size: 16,
              ),
              label: Text(
                media.itemCount > 1 ? l10n.activityOpenFolder : l10n.actionOpen,
              ),
              onPressed: () {
                if (media.itemCount > 1) {
                  unawaited(PeerBoltPlatformChannel.openFolder(File(activePath).parent.path));
                } else {
                  unawaited(PeerBoltPlatformChannel.openFile(activePath));
                }
              },
            ),
          );
        } else {
          final rec = engine.recordForSession(session);
          final destDir = rec?.destDir ?? engine.destDirForSession(session) ?? engine.activeDownloadDir;
          final fileNames = rec?.fileNames ?? engine.fileNamesForSession(session);
          if (destDir.isNotEmpty && fileNames.length == 1 && (rec?.fileCount ?? 1) == 1) {
            final fullPath = '$destDir${Platform.pathSeparator}${fileNames.first}';
            actions.add(
              FilledButton.tonalIcon(
                icon: const Icon(Icons.open_in_new_rounded, size: 16),
                label: Text(l10n.notifActionOpenFile),
                onPressed: () async {
                  if (PeerBoltEngineService.isAndroidScopedStorageUri(destDir)) {
                    final firstName =
                        (rec != null && rec.fileNames.isNotEmpty) ? rec.fileNames.first : '';
                    final opened = firstName.isNotEmpty &&
                        await PeerBoltPlatformChannel.openScopedFile(
                          rootUri: destDir,
                          relativePath: firstName,
                        );
                    if (!opened) {
                      unawaited(PeerBoltPlatformChannel.openFolder(destDir));
                    }
                  } else if (await File(fullPath).exists()) {
                    unawaited(PeerBoltPlatformChannel.openFile(fullPath));
                  } else {
                    unawaited(PeerBoltPlatformChannel.openFolder(destDir));
                  }
                },
              ),
            );
          } else if (destDir.isNotEmpty) {
            actions.add(
              FilledButton.tonalIcon(
                icon: const Icon(Icons.folder_open_rounded, size: 16),
                label: Text(l10n.activityOpenFolder),
                onPressed: () {
                  unawaited(PeerBoltPlatformChannel.openFolder(destDir));
                },
              ),
            );
          }
        }
      } else if ((state == FfiSessionState.failed || state == FfiSessionState.cancelled) &&
          isRecv) {
        final partials = ref.watch(partialTransfersProvider);
        if (partials.isNotEmpty) {
          actions.add(
            OutlinedButton.icon(
              icon: const Icon(Icons.cleaning_services_outlined, size: 16),
              label: Text(l10n.mainInspectPartials),
              onPressed: () {
                ref.read(activityTabIndexProvider.notifier).state = 2;
                ref.read(dismissedSessionProvider.notifier).state = session;
              },
            ),
          );
        }
      }

      actions.add(
        TextButton(
          onPressed: () => ref.read(dismissedSessionProvider.notifier).state = session,
          child: Text(l10n.actionDismiss),
        ),
      );

      return SizedBox(
        width: double.infinity,
        child: Wrap(
          alignment: WrapAlignment.end,
          spacing: 8,
          runSpacing: 4,
          children: actions,
        ),
      );
    }

    if (state == FfiSessionState.waitingForAccept && isRecv) {
      final matching = ref
          .watch(pendingOffersProvider)
          .where((o) => o.session == session)
          .toList();
      if (matching.isNotEmpty) {
        final offer = matching.first;
        return SizedBox(
          width: double.infinity,
          child: Wrap(
            alignment: WrapAlignment.end,
            spacing: 8,
            runSpacing: 4,
            children: [
              TextButton(
                onPressed: () {
                  ref.read(pendingOffersProvider.notifier).removeSession(offer.session);
                  engine.declineOffer(offer.session, blockPeer: false);
                },
                child: Text(l10n.actionDecline),
              ),
              FilledButton.tonalIcon(
                icon: const Icon(Icons.tune_rounded, size: 16),
                label: Text(l10n.transferReviewOffer),
                onPressed: () => showIncomingOfferSheet(context, ref, offer),
              ),
            ],
          ),
        );
      }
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
                ? l10n.transferCancelDeleteDialogBody
                : l10n.transferPauseDialogBody,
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
      if (confirmed == true && session > 0) {
        engine.cancelSession(session, deletePartial: deletePartial);
      }
    }

    final isPreTransfer = tickBytesDone == 0 &&
        (state == FfiSessionState.connecting ||
            state == FfiSessionState.handshaking ||
            state == FfiSessionState.waitingForSas ||
            state == FfiSessionState.waitingForAccept ||
            state == FfiSessionState.manifest);
    if (isPreTransfer) {
      return SizedBox(
        width: double.infinity,
        child: Wrap(
          alignment: WrapAlignment.end,
          spacing: 8,
          runSpacing: 4,
          children: [
            TextButton(
              onPressed: session > 0
                  ? () {
                      engine.cancelSession(session, deletePartial: false);
                      ref.read(dismissedSessionProvider.notifier).state = session;
                    }
                  : null,
              child: Text(l10n.actionCancel, style: const TextStyle(color: Colors.red)),
            ),
          ],
        ),
      );
    }

    return SizedBox(
      width: double.infinity,
      child: Wrap(
        alignment: WrapAlignment.end,
        spacing: 8,
        runSpacing: 4,
        children: [
          TextButton(
            onPressed: session > 0 ? () => confirmStopTransfer(deletePartial: false) : null,
            child: Text(l10n.transferPauseDisconnect, style: const TextStyle(color: Colors.blueGrey)),
          ),
          TextButton(
            onPressed: session > 0 ? () => confirmStopTransfer(deletePartial: true) : null,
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
