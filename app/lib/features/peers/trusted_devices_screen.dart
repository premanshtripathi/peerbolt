// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../l10n/l10n.dart';
import '../../bridge_generated/models.dart';
import '../../core/engine_controller.dart';

/// Trusted Devices management screen (§5.6, §10.2, Phase 5 #32).
///
/// Allows inspecting SAS-verified peers, toggling per-peer Auto-Accept directly
/// (safe files up to 2 GiB; executable extensions still require manual confirmation),
/// blocking devices, or forgetting/revoking keys.
class TrustedDevicesScreen extends ConsumerWidget {
  const TrustedDevicesScreen({super.key});

  Color _levelColor(FfiTrustLevel level) {
    switch (level) {
      case FfiTrustLevel.trusted:
        return Colors.green;
      case FfiTrustLevel.verified:
        return Colors.blue;
      case FfiTrustLevel.blocked:
        return Colors.red;
      case FfiTrustLevel.unknown:
        return Colors.grey;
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

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final trustedPeers = ref.watch(trustedPeersProvider);
    if (trustedPeers.isEmpty) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        ref.read(trustedPeersProvider.notifier).refresh();
      });
    }

    return Scaffold(
      appBar: AppBar(
        title: Text(context.l10n.trustedTitle, style: const TextStyle(fontWeight: FontWeight.bold)),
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
              child: Padding(
                padding: const EdgeInsets.all(24.0),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Icon(Icons.verified_user_outlined, size: 48, color: Colors.grey),
                    const SizedBox(height: 12),
                    Text(
                      context.l10n.trustedEmptyTitle,
                      style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600),
                    ),
                    const SizedBox(height: 6),
                    Text(
                      context.l10n.trustedEmptyBody,
                      textAlign: TextAlign.center,
                      style: const TextStyle(color: Colors.grey, fontSize: 13),
                    ),
                  ],
                ),
              ),
            )
          : Column(
              children: [
                Container(
                  width: double.infinity,
                  margin: const EdgeInsets.fromLTRB(12, 12, 12, 4),
                  padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                  decoration: BoxDecoration(
                    color: Theme.of(context)
                        .colorScheme
                        .surfaceContainerHighest
                        .withValues(alpha: 0.45),
                    borderRadius: BorderRadius.circular(12),
                  ),
                  child: Row(
                    children: [
                      const Icon(Icons.shield_outlined, size: 18, color: Colors.green),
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
                    padding: const EdgeInsets.all(12),
                    itemCount: trustedPeers.length,
                    separatorBuilder: (_, __) => const SizedBox(height: 8),
                    itemBuilder: (ctx, idx) {
                      final peer = trustedPeers[idx];
                      final lastSeenDate =
                          DateTime.fromMillisecondsSinceEpoch(peer.lastSeenEpochMs);
                      final color = _levelColor(peer.trustLevel);
                      final isBlocked = peer.trustLevel == FfiTrustLevel.blocked;
                      final isAutoAccept = peer.trustLevel == FfiTrustLevel.trusted;
                      final canToggleAutoAccept =
                          peer.trustLevel == FfiTrustLevel.verified ||
                              peer.trustLevel == FfiTrustLevel.trusted;
                      final shortId = peer.peerIdHex.length > 12
                          ? '${peer.peerIdHex.substring(0, 12)}…'
                          : peer.peerIdHex;

                      return Card(
                        elevation: 0,
                        shape: RoundedRectangleBorder(
                          borderRadius: BorderRadius.circular(14),
                          side: BorderSide(
                            color: Theme.of(ctx).colorScheme.outlineVariant,
                          ),
                        ),
                        child: Padding(
                          padding: const EdgeInsets.fromLTRB(12, 10, 6, 10),
                          child: Column(
                            children: [
                              Row(
                                children: [
                                  CircleAvatar(
                                    backgroundColor: color.withValues(alpha: 0.16),
                                    child: Icon(
                                      isBlocked
                                          ? Icons.block
                                          : (isAutoAccept
                                              ? Icons.verified_user
                                              : Icons.devices),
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
                                                  fontWeight: FontWeight.bold,
                                                  fontSize: 15,
                                                ),
                                                overflow: TextOverflow.ellipsis,
                                              ),
                                              Container(
                                                padding: const EdgeInsets.symmetric(
                                                  horizontal: 7,
                                                  vertical: 2,
                                                ),
                                                decoration: BoxDecoration(
                                                  color: color.withValues(alpha: 0.15),
                                                  borderRadius: BorderRadius.circular(8),
                                                ),
                                                child: Text(
                                                  _levelLabel(context, peer.trustLevel),
                                                  style: TextStyle(
                                                    fontSize: 10,
                                                    fontWeight: FontWeight.bold,
                                                    color: color,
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
                                      final notifier =
                                          ref.read(trustedPeersProvider.notifier);
                                      if (action == 'trusted') {
                                        notifier.setTrust(
                                          peer.peerIdHex,
                                          FfiTrustLevel.trusted,
                                        );
                                      } else if (action == 'verified') {
                                        notifier.setTrust(
                                          peer.peerIdHex,
                                          FfiTrustLevel.verified,
                                        );
                                      } else if (action == 'blocked') {
                                        notifier.setTrust(
                                          peer.peerIdHex,
                                          FfiTrustLevel.blocked,
                                        );
                                      } else if (action == 'forget') {
                                        notifier.forget(peer.peerIdHex);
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
                              if (canToggleAutoAccept) ...[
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
                                      value: isAutoAccept,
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
                                if (isAutoAccept) ...[
                                  const SizedBox(height: 4),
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
                                    onChanged: (val) {
                                      ref.read(trustedPeersProvider.notifier).setPolicy(
                                            peerId: peer.peerIdHex,
                                            autoAcceptFiles: val,
                                            autoAcceptClipboard: peer.autoAcceptClipboard,
                                            autoCopyClipboard: peer.autoCopyClipboard,
                                            maxSessionBytes: peer.maxSessionBytes,
                                          );
                                    },
                                  ),
                                  if (peer.autoAcceptFiles)
                                    Padding(
                                      padding: const EdgeInsets.only(left: 4, right: 4, bottom: 4),
                                      child: Row(
                                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                                        children: [
                                          Text(
                                            context.l10n.trustedAutoAcceptMaxSize,
                                            style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w500),
                                          ),
                                          DropdownButton<int>(
                                            isDense: true,
                                            value: const [
                                              2 * 1024 * 1024 * 1024,
                                              10 * 1024 * 1024 * 1024,
                                              50 * 1024 * 1024 * 1024,
                                              10 * 1024 * 1024 * 1024 * 1024,
                                            ].contains(peer.maxSessionBytes)
                                                ? peer.maxSessionBytes
                                                : 2 * 1024 * 1024 * 1024,
                                            items: [
                                              const DropdownMenuItem(value: 2 * 1024 * 1024 * 1024, child: Text('2 GiB')),
                                              const DropdownMenuItem(value: 10 * 1024 * 1024 * 1024, child: Text('10 GiB')),
                                              const DropdownMenuItem(value: 50 * 1024 * 1024 * 1024, child: Text('50 GiB')),
                                              DropdownMenuItem(value: 10 * 1024 * 1024 * 1024 * 1024, child: Text(context.l10n.trustedUnlimited)),
                                            ],
                                            onChanged: (cap) {
                                              if (cap == null) return;
                                              ref.read(trustedPeersProvider.notifier).setPolicy(
                                                    peerId: peer.peerIdHex,
                                                    autoAcceptFiles: peer.autoAcceptFiles,
                                                    autoAcceptClipboard: peer.autoAcceptClipboard,
                                                    autoCopyClipboard: peer.autoCopyClipboard,
                                                    maxSessionBytes: cap,
                                                  );
                                            },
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
                                    onChanged: (val) {
                                      ref.read(trustedPeersProvider.notifier).setPolicy(
                                            peerId: peer.peerIdHex,
                                            autoAcceptFiles: peer.autoAcceptFiles,
                                            autoAcceptClipboard: val,
                                            autoCopyClipboard: peer.autoCopyClipboard,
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
                                    value: peer.autoCopyClipboard,
                                    onChanged: (val) {
                                      ref.read(trustedPeersProvider.notifier).setPolicy(
                                            peerId: peer.peerIdHex,
                                            autoAcceptFiles: peer.autoAcceptFiles,
                                            autoAcceptClipboard: peer.autoAcceptClipboard,
                                            autoCopyClipboard: val,
                                            maxSessionBytes: peer.maxSessionBytes,
                                          );
                                    },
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
