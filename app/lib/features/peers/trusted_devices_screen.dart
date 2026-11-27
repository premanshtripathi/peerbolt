// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../bridge_generated/models.dart';
import '../../core/engine_controller.dart';

/// Trusted Devices management screen (§5.6, §10.2).
///
/// Allows inspecting paired peers, updating trust classifications
/// (Verified, Trusted, Blocked), and one-tap forgetting/revocation.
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

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final trustedPeers = ref.watch(trustedPeersProvider);

    return Scaffold(
      appBar: AppBar(
        title: const Text('Trusted Devices'),
        actions: [
          IconButton(
            icon: const Icon(Icons.refresh),
            tooltip: 'Refresh',
            onPressed: () => ref.read(trustedPeersProvider.notifier).refresh(),
          ),
        ],
      ),
      body: trustedPeers.isEmpty
          ? const Center(
              child: Text(
                'No paired or trusted devices yet.\nPair with a QR code or SAS PIN to add devices.',
                textAlign: TextAlign.center,
                style: TextStyle(color: Colors.grey),
              ),
            )
          : ListView.separated(
              padding: const EdgeInsets.all(12),
              itemCount: trustedPeers.length,
              separatorBuilder: (_, __) => const Divider(height: 1),
              itemBuilder: (ctx, idx) {
                final peer = trustedPeers[idx];
                final lastSeenDate = DateTime.fromMillisecondsSinceEpoch(peer.lastSeenEpochMs);

                return ListTile(
                  leading: CircleAvatar(
                    backgroundColor: _levelColor(peer.trustLevel).withValues(alpha: 0.2),
                    child: Icon(
                      peer.trustLevel == FfiTrustLevel.blocked ? Icons.block : Icons.devices,
                      color: _levelColor(peer.trustLevel),
                    ),
                  ),
                  title: Text(peer.displayName, style: const TextStyle(fontWeight: FontWeight.bold)),
                  subtitle: Text(
                    'Last seen: ${lastSeenDate.toLocal().toString().split('.').first}\nID: ${peer.peerIdHex.substring(0, 12)}…',
                    style: const TextStyle(fontSize: 12),
                  ),
                  isThreeLine: true,
                  trailing: PopupMenuButton<String>(
                    onSelected: (action) {
                      final notifier = ref.read(trustedPeersProvider.notifier);
                      if (action == 'trusted') {
                        notifier.setTrust(peer.peerIdHex, FfiTrustLevel.trusted);
                      } else if (action == 'verified') {
                        notifier.setTrust(peer.peerIdHex, FfiTrustLevel.verified);
                      } else if (action == 'blocked') {
                        notifier.setTrust(peer.peerIdHex, FfiTrustLevel.blocked);
                      } else if (action == 'forget') {
                        notifier.forget(peer.peerIdHex);
                      }
                    },
                    itemBuilder: (ctx) => [
                      const PopupMenuItem(
                        value: 'trusted',
                        child: Text('Set as Trusted (Auto-accept)'),
                      ),
                      const PopupMenuItem(
                        value: 'verified',
                        child: Text('Set as Verified (Ask each time)'),
                      ),
                      const PopupMenuItem(
                        value: 'blocked',
                        child: Text('Block Device'),
                      ),
                      const PopupMenuDivider(),
                      const PopupMenuItem(
                        value: 'forget',
                        child: Text('Forget Device', style: TextStyle(color: Colors.red)),
                      ),
                    ],
                  ),
                );
              },
            ),
    );
  }
}

