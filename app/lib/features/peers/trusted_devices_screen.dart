// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../l10n/l10n.dart';
import '../../bridge_generated/models.dart';
import '../../core/app_theme.dart';
import '../../core/engine_controller.dart';
import '../../core/speed_units.dart';

const int kUnlimitedAutoAcceptBytes = 10 * 1024 * 1024 * 1024 * 1024;
const int _kBinBytesPerMB = 1024 * 1024;
const int _kBinBytesPerGB = 1024 * 1024 * 1024;
const int _kBinBytesPerTB = 1024 * 1024 * 1024 * 1024;
const int _kDecBytesPerMB = 1000 * 1000;
const int _kDecBytesPerGB = 1000 * 1000 * 1000;
const int _kDecBytesPerTB = 1000 * 1000 * 1000 * 1000;

enum _SizeUnit { mb, gb, tb }

int _unitMultiplier(_SizeUnit unit, bool binary) => switch (unit) {
      _SizeUnit.mb => binary ? _kBinBytesPerMB : _kDecBytesPerMB,
      _SizeUnit.gb => binary ? _kBinBytesPerGB : _kDecBytesPerGB,
      _SizeUnit.tb => binary ? _kBinBytesPerTB : _kDecBytesPerTB,
    };

String _unitSuffix(_SizeUnit unit, bool binary) => switch (unit) {
      _SizeUnit.mb => binary ? 'MiB' : 'MB',
      _SizeUnit.gb => binary ? 'GiB' : 'GB',
      _SizeUnit.tb => binary ? 'TiB' : 'TB',
    };

String formatAutoAcceptLimit(
  int bytes,
  String unlimitedLabel, {
  SpeedUnit speedUnit = SpeedUnit.mbPerSec,
}) {
  if (bytes <= 0 || bytes >= kUnlimitedAutoAcceptBytes) {
    return unlimitedLabel;
  }
  final binary = usesBinaryByteUnits(speedUnit);
  final tbDiv = _unitMultiplier(_SizeUnit.tb, binary);
  final gbDiv = _unitMultiplier(_SizeUnit.gb, binary);
  final mbDiv = _unitMultiplier(_SizeUnit.mb, binary);
  String trimNum(double v) {
    final s = v.toStringAsFixed(v == v.roundToDouble() ? 0 : 2);
    return s.contains('.') ? s.replaceFirst(RegExp(r'\.?0+$'), '') : s;
  }

  if (bytes >= tbDiv) {
    return '${trimNum(bytes / tbDiv)} ${_unitSuffix(_SizeUnit.tb, binary)}';
  }
  if (bytes >= gbDiv) {
    return '${trimNum(bytes / gbDiv)} ${_unitSuffix(_SizeUnit.gb, binary)}';
  }
  final mb = bytes / mbDiv;
  return '${trimNum(mb < 1 ? 1 : mb)} ${_unitSuffix(_SizeUnit.mb, binary)}';
}

/// Trusted Devices management screen (§5.6, §10.2, Phase 5 #32).
///
/// Allows inspecting SAS-verified peers, toggling per-peer Auto-Accept with a
/// custom per-device max file size limit (executables/scripts always prompt),
/// blocking devices, or forgetting/revoking keys.
class TrustedDevicesScreen extends ConsumerStatefulWidget {
  const TrustedDevicesScreen({super.key});

  @override
  ConsumerState<TrustedDevicesScreen> createState() => _TrustedDevicesScreenState();
}

class _TrustedDevicesScreenState extends ConsumerState<TrustedDevicesScreen> {
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      if (ref.read(trustedPeersProvider).isEmpty) {
        ref.read(trustedPeersProvider.notifier).refresh();
      }
    });
  }

  Color _levelColor(BuildContext context, FfiTrustLevel level) {
    final cs = Theme.of(context).colorScheme;
    final pb = context.pbColors;
    switch (level) {
      case FfiTrustLevel.trusted:
        return pb.success;
      case FfiTrustLevel.verified:
        return cs.primary;
      case FfiTrustLevel.blocked:
        return cs.error;
      case FfiTrustLevel.unknown:
        return cs.onSurfaceVariant;
    }
  }

  String _levelLabel(BuildContext context, FfiTrustLevel level) {
    switch (level) {
      case FfiTrustLevel.trusted:
        return context.l10n.trustLevelTrusted;
      case FfiTrustLevel.verified:
        return context.l10n.trustLevelVerified;
      case FfiTrustLevel.blocked:
        return context.l10n.trustLevelBlocked;
      case FfiTrustLevel.unknown:
        return context.l10n.trustLevelUnverified;
    }
  }

  Future<void> _showCustomSizeLimitDialog(
    BuildContext context,
    FfiTrustedPeer peer,
  ) async {
    final chosenBytes = await showDialog<int>(
      context: context,
      builder: (_) => _AutoAcceptSizeLimitDialog(
        initialMaxBytes: peer.maxSessionBytes,
        useBinaryUnits: usesBinaryByteUnits(
          ref.read(appSettingsProvider).speedUnit,
        ),
      ),
    );

    if (chosenBytes != null && mounted) {
      ref.read(trustedPeersProvider.notifier).setPolicy(
            peerId: peer.peerIdHex,
            autoAcceptFiles: peer.autoAcceptFiles,
            autoAcceptClipboard: peer.autoAcceptClipboard,
            autoCopyClipboard: peer.autoCopyClipboard,
            maxSessionBytes: chosenBytes,
          );
    }
  }

  @override
  Widget build(BuildContext context) {
    final speedUnit = ref.watch(appSettingsProvider.select((s) => s.speedUnit));
    final trustedPeers = ref.watch(trustedPeersProvider);

    final cs = Theme.of(context).colorScheme;
    final pb = context.pbColors;
    final hPad = pbResponsiveHorizontalPadding(
      context,
      maxContentWidth: 900,
      minPadding: 14,
    );

    return Scaffold(
      backgroundColor: context.pbColors.hasAmbientBackdrop ? Colors.transparent : null,
      appBar: AppBar(
        title: Text(context.l10n.trustedTitle),
        actions: [
          IconButton(
            icon: const Icon(Icons.refresh),
            tooltip: context.l10n.actionRefresh,
            onPressed: () => ref.read(trustedPeersProvider.notifier).refresh(),
          ),
        ],
      ),
      body: trustedPeers.isEmpty
          ? Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 420),
                child: Padding(
                  padding: const EdgeInsets.all(24.0),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Container(
                        width: 64,
                        height: 64,
                        decoration: BoxDecoration(
                          color: cs.primaryContainer,
                          borderRadius: BorderRadius.circular(18),
                        ),
                        child: Icon(
                          Icons.verified_user_outlined,
                          size: 32,
                          color: cs.primary,
                        ),
                      ),
                      const SizedBox(height: 14),
                      Text(
                        context.l10n.trustedEmptyTitle,
                        textAlign: TextAlign.center,
                        style: Theme.of(context).textTheme.titleMedium?.copyWith(
                              fontWeight: FontWeight.w700,
                            ),
                      ),
                      const SizedBox(height: 6),
                      Text(
                        context.l10n.trustedEmptyBody,
                        textAlign: TextAlign.center,
                        style: TextStyle(color: cs.onSurfaceVariant, fontSize: 13),
                      ),
                    ],
                  ),
                ),
              ),
            )
          : Column(
              children: [
                Container(
                  width: double.infinity,
                  margin: EdgeInsets.fromLTRB(hPad, 12, hPad, 6),
                  padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                  decoration: BoxDecoration(
                    color: pb.successSoft,
                    borderRadius: BorderRadius.circular(12),
                    border: Border.all(color: pb.success.withValues(alpha: 0.28)),
                  ),
                  child: Row(
                    children: [
                      Icon(Icons.shield_outlined, size: 18, color: pb.success),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Text(
                          context.l10n.trustedAutoAcceptBanner,
                          style: const TextStyle(fontSize: 12),
                        ),
                      ),
                    ],
                  ),
                ),
                Expanded(
                  child: ListView.separated(
                    padding: EdgeInsets.fromLTRB(hPad, 6, hPad, 16),
                    itemCount: trustedPeers.length,
                    separatorBuilder: (_, __) => const SizedBox(height: 10),
                    itemBuilder: (context, index) {
                      final peer = trustedPeers[index];
                      final color = _levelColor(context, peer.trustLevel);
                      final isTrusted = peer.trustLevel == FfiTrustLevel.trusted;
                      final isBlocked = peer.trustLevel == FfiTrustLevel.blocked;
                      final lastSeenDate = DateTime.fromMillisecondsSinceEpoch(
                        peer.lastSeenEpochMs,
                        isUtc: true,
                      );
                      final shortId = PeerBoltEngineService.formatShortPeerId(peer.peerIdHex);
                      final limitLabel = formatAutoAcceptLimit(
                        peer.maxSessionBytes,
                        context.l10n.trustedUnlimited,
                        speedUnit: speedUnit,
                      );

                      return Card(
                        margin: EdgeInsets.zero,
                        child: Padding(
                          padding: const EdgeInsets.fromLTRB(12, 10, 8, 10),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Row(
                                children: [
                                  CircleAvatar(
                                    backgroundColor: color.withValues(alpha: 0.14),
                                    child: Icon(
                                      isBlocked
                                          ? Icons.block
                                          : isTrusted
                                              ? Icons.verified_user
                                              : Icons.devices,
                                      color: color,
                                    ),
                                  ),
                                  const SizedBox(width: 12),
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment: CrossAxisAlignment.start,
                                      children: [
                                        Semantics(
                                          header: true,
                                          label: '${peer.displayName}, ${_levelLabel(context, peer.trustLevel)}',
                                          child: Wrap(
                                            spacing: 8,
                                            runSpacing: 4,
                                            crossAxisAlignment: WrapCrossAlignment.center,
                                            children: [
                                              Text(
                                                peer.displayName,
                                                style: const TextStyle(
                                                  fontWeight: FontWeight.w600,
                                                  fontSize: 15,
                                                ),
                                              ),
                                              Container(
                                                padding: const EdgeInsets.symmetric(
                                                  horizontal: 7,
                                                  vertical: 2,
                                                ),
                                                decoration: BoxDecoration(
                                                  color: color.withValues(alpha: 0.12),
                                                  borderRadius: BorderRadius.circular(6),
                                                  border: Border.all(
                                                    color: color.withValues(alpha: 0.35),
                                                  ),
                                                ),
                                                child: Text(
                                                  _levelLabel(context, peer.trustLevel),
                                                  style: TextStyle(
                                                    color: color,
                                                    fontSize: 11,
                                                    fontWeight: FontWeight.w600,
                                                  ),
                                                ),
                                              ),
                                            ],
                                          ),
                                        ),
                                        const SizedBox(height: 2),
                                        Text(
                                          context.l10n.trustedLastSeen(
                                            lastSeenDate.toLocal().toString().split('.').first,
                                            shortId,
                                          ),
                                          style: const TextStyle(
                                            fontSize: 11,
                                            color: Colors.grey,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                  PopupMenuButton<String>(
                                    onSelected: (action) {
                                      final notifier = ref.read(trustedPeersProvider.notifier);
                                      switch (action) {
                                        case 'verified':
                                          notifier.setTrust(
                                            peer.peerIdHex,
                                            FfiTrustLevel.verified,
                                          );
                                          break;
                                        case 'blocked':
                                          notifier.setTrust(
                                            peer.peerIdHex,
                                            FfiTrustLevel.blocked,
                                          );
                                          break;
                                        case 'forget':
                                          notifier.forget(peer.peerIdHex);
                                          break;
                                      }
                                    },
                                    itemBuilder: (ctx) => [
                                      if (isBlocked)
                                        PopupMenuItem(
                                          value: 'verified',
                                          child: Text(context.l10n.trustedUnblockAction),
                                        )
                                      else
                                        PopupMenuItem(
                                          value: 'blocked',
                                          child: Text(context.l10n.trustedBlockAction),
                                        ),
                                      const PopupMenuDivider(),
                                      PopupMenuItem(
                                        value: 'forget',
                                        child: Text(
                                          context.l10n.trustedForgetAction,
                                          style: const TextStyle(color: Colors.red),
                                        ),
                                      ),
                                    ],
                                  ),
                                ],
                              ),
                              if (!isBlocked) ...[
                                const Divider(height: 14),
                                Row(
                                  children: [
                                    const SizedBox(width: 4),
                                    Expanded(
                                      child: Column(
                                        crossAxisAlignment: CrossAxisAlignment.start,
                                        children: [
                                          Text(
                                            context.l10n.trustedDeviceLabel,
                                            style: const TextStyle(
                                              fontSize: 13,
                                              fontWeight: FontWeight.w600,
                                            ),
                                          ),
                                          Text(
                                            context.l10n.trustedDeviceSubtitle,
                                            style: const TextStyle(
                                              fontSize: 11,
                                              color: Colors.grey,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                    Switch(
                                      value: isTrusted,
                                      onChanged: (enabled) {
                                        ref.read(trustedPeersProvider.notifier).setTrust(
                                              peer.peerIdHex,
                                              enabled
                                                  ? FfiTrustLevel.trusted
                                                  : FfiTrustLevel.verified,
                                            );
                                      },
                                    ),
                                  ],
                                ),
                                if (isTrusted) ...[
                                  SwitchListTile(
                                    dense: true,
                                    contentPadding: const EdgeInsets.only(left: 4, right: 0),
                                    title: Text(
                                      context.l10n.trustedAutoAcceptFilesTitle,
                                      style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w500),
                                    ),
                                    subtitle: Text(
                                      context.l10n.trustedAutoAcceptFilesSubtitle,
                                      style: const TextStyle(fontSize: 11),
                                    ),
                                    value: peer.autoAcceptFiles,
                                    onChanged: (enabled) {
                                      ref.read(trustedPeersProvider.notifier).setPolicy(
                                            peerId: peer.peerIdHex,
                                            autoAcceptFiles: enabled,
                                            autoAcceptClipboard: peer.autoAcceptClipboard,
                                            autoCopyClipboard: peer.autoCopyClipboard,
                                            maxSessionBytes: peer.maxSessionBytes,
                                          );
                                    },
                                  ),
                                  if (peer.autoAcceptFiles)
                                    Padding(
                                      padding: const EdgeInsets.only(left: 4, right: 8, bottom: 4),
                                      child: Row(
                                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                                        children: [
                                          Expanded(
                                            child: Text(
                                              context.l10n.trustedAutoAcceptMaxSize,
                                              style: const TextStyle(
                                                fontSize: 12,
                                                fontWeight: FontWeight.w500,
                                              ),
                                            ),
                                          ),
                                          TextButton.icon(
                                            key: Key('auto_accept_size_${peer.peerIdHex}'),
                                            icon: const Icon(Icons.edit_outlined, size: 15),
                                            label: Text(limitLabel),
                                            onPressed: () => _showCustomSizeLimitDialog(
                                              context,
                                              peer,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                  SwitchListTile(
                                    dense: true,
                                    contentPadding: const EdgeInsets.only(left: 4, right: 0),
                                    title: Text(
                                      context.l10n.trustedAutoAcceptClipboardTitle,
                                      style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w500),
                                    ),
                                    subtitle: Text(
                                      context.l10n.trustedAutoAcceptClipboardSubtitle,
                                      style: const TextStyle(fontSize: 11),
                                    ),
                                    value: peer.autoAcceptClipboard,
                                    onChanged: (enabled) {
                                      ref.read(trustedPeersProvider.notifier).setPolicy(
                                            peerId: peer.peerIdHex,
                                            autoAcceptFiles: peer.autoAcceptFiles,
                                            autoAcceptClipboard: enabled,
                                            autoCopyClipboard:
                                                enabled ? peer.autoCopyClipboard : false,
                                            maxSessionBytes: peer.maxSessionBytes,
                                          );
                                    },
                                  ),
                                  SwitchListTile(
                                    dense: true,
                                    contentPadding: const EdgeInsets.only(left: 4, right: 0),
                                    title: Text(
                                      context.l10n.trustedAutoCopyClipboardTitle,
                                      style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w500),
                                    ),
                                    subtitle: Text(
                                      context.l10n.trustedAutoCopyClipboardSubtitle,
                                      style: const TextStyle(fontSize: 11),
                                    ),
                                    value: peer.autoAcceptClipboard && peer.autoCopyClipboard,
                                    onChanged: peer.autoAcceptClipboard
                                        ? (enabled) {
                                            ref.read(trustedPeersProvider.notifier).setPolicy(
                                                  peerId: peer.peerIdHex,
                                                  autoAcceptFiles: peer.autoAcceptFiles,
                                                  autoAcceptClipboard: peer.autoAcceptClipboard,
                                                  autoCopyClipboard: enabled,
                                                  maxSessionBytes: peer.maxSessionBytes,
                                                );
                                          }
                                        : null,
                                  ),
                                ],
                              ],
                            ],
                          ),
                        ),
                      );
                    },
                  ),
                ),
              ],
            ),
    );
  }
}


class _AutoAcceptSizeLimitDialog extends StatefulWidget {
  final int initialMaxBytes;
  final bool useBinaryUnits;

  const _AutoAcceptSizeLimitDialog({
    required this.initialMaxBytes,
    required this.useBinaryUnits,
  });

  @override
  State<_AutoAcceptSizeLimitDialog> createState() =>
      _AutoAcceptSizeLimitDialogState();
}

class _AutoAcceptSizeLimitDialogState extends State<_AutoAcceptSizeLimitDialog> {
  late final TextEditingController _controller;
  late bool _unlimited;
  late _SizeUnit _unit;
  String? _errorText;

  @override
  void initState() {
    super.initState();
    final bytes = widget.initialMaxBytes;
    _unlimited = bytes >= kUnlimitedAutoAcceptBytes || bytes <= 0;
    _unit = _SizeUnit.gb;
    String initialValue = '2';

    if (!_unlimited) {
      String fmt(double v) {
        final s = v.toStringAsFixed(v == v.roundToDouble() ? 0 : 2);
        return s.contains('.') ? s.replaceFirst(RegExp(r'\.?0+$'), '') : s;
      }

      final binary = widget.useBinaryUnits;
      final tbDiv = _unitMultiplier(_SizeUnit.tb, binary);
      final gbDiv = _unitMultiplier(_SizeUnit.gb, binary);
      final mbDiv = _unitMultiplier(_SizeUnit.mb, binary);
      if (bytes >= tbDiv) {
        _unit = _SizeUnit.tb;
        initialValue = fmt(bytes / tbDiv);
      } else if (bytes >= gbDiv) {
        _unit = _SizeUnit.gb;
        initialValue = fmt(bytes / gbDiv);
      } else {
        _unit = _SizeUnit.mb;
        initialValue = fmt((bytes / mbDiv).clamp(1, binary ? 1024 : 1000));
      }
    }

    _controller = TextEditingController(text: initialValue);
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  int? _parseBytes() {
    if (_unlimited) return kUnlimitedAutoAcceptBytes;
    final parsed = double.tryParse(_controller.text.trim());
    if (parsed == null || !parsed.isFinite || parsed <= 0) return null;
    final binary = widget.useBinaryUnits;
    final mult = _unitMultiplier(_unit, binary);
    final minBytes = _unitMultiplier(_SizeUnit.mb, binary);
    final raw = (parsed * mult).round();
    if (raw < minBytes || raw > kUnlimitedAutoAcceptBytes) {
      return null;
    }
    return raw;
  }

  void _applyPreset(double value, _SizeUnit presetUnit) {
    setState(() {
      _unlimited = false;
      _unit = presetUnit;
      _controller.text = value == value.roundToDouble()
          ? value.round().toString()
          : value.toString();
      _errorText = null;
    });
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    return AlertDialog(
      title: Text(l10n.trustedSizeLimitDialogTitle),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              dense: true,
              title: Text(l10n.trustedSizeLimitUnlimitedToggle),
              subtitle: Text(
                l10n.trustedSizeLimitUnlimitedSubtitle,
                style: const TextStyle(fontSize: 11.5),
              ),
              value: _unlimited,
              onChanged: (val) => setState(() {
                _unlimited = val;
                _errorText = null;
              }),
            ),
            if (!_unlimited) ...[
              const SizedBox(height: 12),
              TextField(
                controller: _controller,
                autofocus: true,
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                inputFormatters: [
                  FilteringTextInputFormatter.allow(RegExp(r'[0-9.]')),
                ],
                onChanged: (_) {
                  if (_errorText != null) {
                    setState(() => _errorText = null);
                  }
                },
                decoration: InputDecoration(
                  labelText: l10n.trustedSizeLimitValueLabel,
                  hintText: l10n.trustedSizeLimitValueHint,
                  errorText: _errorText,
                  border: const OutlineInputBorder(),
                  isDense: true,
                ),
              ),
              const SizedBox(height: 10),
              SegmentedButton<_SizeUnit>(
                showSelectedIcon: false,
                segments: [
                  ButtonSegment(value: _SizeUnit.mb, label: Text(_unitSuffix(_SizeUnit.mb, widget.useBinaryUnits))),
                  ButtonSegment(value: _SizeUnit.gb, label: Text(_unitSuffix(_SizeUnit.gb, widget.useBinaryUnits))),
                  ButtonSegment(value: _SizeUnit.tb, label: Text(_unitSuffix(_SizeUnit.tb, widget.useBinaryUnits))),
                ],
                selected: {_unit},
                onSelectionChanged: (sel) => setState(() {
                  _unit = sel.first;
                  _errorText = null;
                }),
              ),
            ],
            const SizedBox(height: 12),
            Text(
              l10n.trustedSizeLimitQuickPresets,
              style: Theme.of(context).textTheme.labelSmall,
            ),
            const SizedBox(height: 6),
            Wrap(
              spacing: 6,
              runSpacing: 6,
              children: [
                ActionChip(
                  label: Text('100 ${_unitSuffix(_SizeUnit.mb, widget.useBinaryUnits)}'),
                  visualDensity: VisualDensity.compact,
                  onPressed: () => _applyPreset(100, _SizeUnit.mb),
                ),
                ActionChip(
                  label: Text('1 ${_unitSuffix(_SizeUnit.gb, widget.useBinaryUnits)}'),
                  visualDensity: VisualDensity.compact,
                  onPressed: () => _applyPreset(1, _SizeUnit.gb),
                ),
                ActionChip(
                  label: Text('5 ${_unitSuffix(_SizeUnit.gb, widget.useBinaryUnits)}'),
                  visualDensity: VisualDensity.compact,
                  onPressed: () => _applyPreset(5, _SizeUnit.gb),
                ),
                ActionChip(
                  label: Text('25 ${_unitSuffix(_SizeUnit.gb, widget.useBinaryUnits)}'),
                  visualDensity: VisualDensity.compact,
                  onPressed: () => _applyPreset(25, _SizeUnit.gb),
                ),
                ActionChip(
                  label: Text(l10n.trustedUnlimited),
                  visualDensity: VisualDensity.compact,
                  onPressed: () => setState(() {
                    _unlimited = true;
                    _errorText = null;
                  }),
                ),
              ],
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(l10n.actionCancel),
        ),
        FilledButton(
          onPressed: () {
            final bytes = _parseBytes();
            if (bytes == null) {
              setState(() => _errorText = l10n.trustedSizeLimitInvalidError);
              return;
            }
            Navigator.pop(context, bytes);
          },
          child: Text(l10n.actionSave),
        ),
      ],
    );
  }
}
