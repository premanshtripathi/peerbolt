import 'dart:io';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../l10n/l10n.dart';
import '../../bridge_generated/models.dart';
import '../../core/engine_controller.dart';
import '../../core/quick_text_helper.dart';
import '../../native_channels/platform_channels.dart';
import 'transfer_history_model.dart';

/// Shows the SAS Pairing Modal (§5.5, §10.2, §10.5).
Future<void> showSasPairingModal(
  BuildContext context,
  WidgetRef ref,
  SasReadyEvent sasEvent, {
  void Function(VoidCallback dismiss)? onRegisterDismiss,
}) {
  bool keyChangeAcknowledged = !sasEvent.keyChanged;

  return showModalBottomSheet<void>(
    context: context,
    isDismissible: false,
    enableDrag: false,
    isScrollControlled: true,
    shape: const RoundedRectangleBorder(
      borderRadius: BorderRadius.vertical(top: Radius.circular(24)),
    ),
    builder: (ctx) {
      onRegisterDismiss?.call(() {
        if (ctx.mounted) Navigator.of(ctx).pop();
      });
      final engine = ref.read(engineServiceProvider);
      // Format 6-digit PIN with spacing for visual readability
      final formattedPin = sasEvent.digits.length == 6
          ? '${sasEvent.digits.substring(0, 3)} ${sasEvent.digits.substring(3)}'
          : sasEvent.digits;

      // Accessible digit-by-digit semantic readout (§10.5)
      final semanticPin = sasEvent.digits.split('').join(' ');

      return StatefulBuilder(
        builder: (ctx, setSheetState) {
          return SafeArea(
            child: SingleChildScrollView(
            padding: EdgeInsets.fromLTRB(24, 24, 24, 24 + MediaQuery.of(ctx).viewInsets.bottom),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                // Prominent Red Banner if identity changed (§5.5, §10.4)
                if (sasEvent.keyChanged)
                  Container(
                    padding: const EdgeInsets.all(12),
                    margin: const EdgeInsets.only(bottom: 16),
                    decoration: BoxDecoration(
                      color: Colors.red.shade100,
                      border: Border.all(color: Colors.red.shade700, width: 2),
                      borderRadius: BorderRadius.circular(12),
                    ),
                    child: Row(
                      children: [
                        Icon(Icons.warning_amber_rounded, color: Colors.red.shade900, size: 28),
                        const SizedBox(width: 12),
                        Expanded(
                          child: Text(
                            "WARNING: ${sasEvent.peerName}'s cryptographic identity changed! "
                            "Only confirm if you know this device was reinstalled or reset.",
                            style: TextStyle(
                              color: Colors.red.shade900,
                              fontWeight: FontWeight.bold,
                              fontSize: 13,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),

                Semantics(
                  header: true,
                  child: Text(
                    sasEvent.keyChanged
                        ? ctx.l10n.sasReverifyTitle
                        : ctx.l10n.sasVerifyConnectionTitle,
                    style: Theme.of(ctx).textTheme.titleLarge?.copyWith(fontWeight: FontWeight.bold),
                    textAlign: TextAlign.center,
                  ),
                ),
                const SizedBox(height: 6),
                Text(
                  'Peer: ${sasEvent.peerName}',
                  textAlign: TextAlign.center,
                  style: const TextStyle(fontWeight: FontWeight.w600, fontSize: 14),
                ),
                const SizedBox(height: 6),
                const Text(
                  'Compare the security code on both screens to defeat network interception:',
                  textAlign: TextAlign.center,
                  style: TextStyle(color: Colors.grey, fontSize: 13),
                ),
                const SizedBox(height: 16),

                // 6-digit PIN with screen-reader accessibility
                Semantics(
                  label: 'Pairing security code: $semanticPin',
                  child: Container(
                    padding: const EdgeInsets.symmetric(vertical: 14),
                    decoration: BoxDecoration(
                      color: Theme.of(ctx).colorScheme.primaryContainer.withValues(alpha: 0.5),
                      borderRadius: BorderRadius.circular(12),
                    ),
                    child: FittedBox(
                      fit: BoxFit.scaleDown,
                      child: Text(
                        formattedPin,
                        style: const TextStyle(
                          fontSize: 32,
                          fontWeight: FontWeight.bold,
                          letterSpacing: 4.0,
                        ),
                        textAlign: TextAlign.center,
                      ),
                    ),
                  ),
                ),

                const SizedBox(height: 12),

                // 4-word high-assurance passphrase (§5.5)
                if (sasEvent.words.isNotEmpty)
                  Semantics(
                    label: 'High assurance security words: ${sasEvent.words.join(' ')}',
                    child: Text(
                      sasEvent.words.join('  •  '),
                      style: const TextStyle(
                        fontStyle: FontStyle.italic,
                        fontSize: 13,
                        color: Colors.blueGrey,
                      ),
                      textAlign: TextAlign.center,
                    ),
                  ),

                if (sasEvent.keyChanged) ...[
                  const SizedBox(height: 12),
                  CheckboxListTile(
                    contentPadding: EdgeInsets.zero,
                    controlAffinity: ListTileControlAffinity.leading,
                    value: keyChangeAcknowledged,
                    onChanged: (v) {
                      setSheetState(() {
                        keyChangeAcknowledged = v ?? false;
                      });
                    },
                    title: Text(
                      'I verified ${sasEvent.peerName} was reset/reinstalled and the codes match',
                      style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
                    ),
                  ),
                ],

                const SizedBox(height: 16),

                // Action Buttons (stacks on narrow/large-text viewports)
                LayoutBuilder(
                  builder: (btnCtx, btnConstraints) {
                    final l10n = btnCtx.l10n;
                    final rejectBtn = OutlinedButton(
                      style: OutlinedButton.styleFrom(
                        foregroundColor: Colors.red,
                        side: const BorderSide(color: Colors.red),
                        padding: const EdgeInsets.symmetric(vertical: 14, horizontal: 12),
                      ),
                      onPressed: () {
                        Navigator.pop(ctx);
                        engine.confirmSas(sasEvent.session, false);
                      },
                      child: Text(
                        l10n.sasDoesNotMatchBlock,
                        textAlign: TextAlign.center,
                      ),
                    );
                    final confirmBtn = ElevatedButton(
                      style: ElevatedButton.styleFrom(
                        backgroundColor:
                            sasEvent.keyChanged ? Colors.deepOrange : Colors.green,
                        foregroundColor: Colors.white,
                        padding: const EdgeInsets.symmetric(vertical: 14, horizontal: 12),
                      ),
                      onPressed: keyChangeAcknowledged
                          ? () {
                              Navigator.pop(ctx);
                              engine.confirmSas(sasEvent.session, true);
                            }
                          : null,
                      child: Text(
                        sasEvent.keyChanged
                            ? l10n.sasTrustNewIdentity
                            : l10n.sasCodesMatchVerify,
                        textAlign: TextAlign.center,
                      ),
                    );
                    final stackVertical = btnConstraints.maxWidth < 360 ||
                        MediaQuery.textScalerOf(btnCtx).scale(14) >= 20;
                    if (stackVertical) {
                      return Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          confirmBtn,
                          const SizedBox(height: 10),
                          rejectBtn,
                        ],
                      );
                    }
                    return Row(
                      children: [
                        Expanded(child: rejectBtn),
                        const SizedBox(width: 12),
                        Expanded(child: confirmBtn),
                      ],
                    );
                  },
                ),
              ],
            ),
          ),
          );
        },
      );
    },
  );
}

/// Shows the Incoming Offer Sheet (§6.7, §10.2, §10.3).
Future<void> showIncomingOfferSheet(
  BuildContext context,
  WidgetRef ref,
  IncomingOfferEvent offer, {
  void Function(VoidCallback dismiss)? onRegisterDismiss,
}) {
  FfiCollisionPolicy selectedPolicy =
      ref.read(engineServiceProvider).defaultCollisionPolicy;

  return showModalBottomSheet<void>(
    context: context,
    isDismissible: false,
    enableDrag: false,
    isScrollControlled: true,
    shape: const RoundedRectangleBorder(
      borderRadius: BorderRadius.vertical(top: Radius.circular(24)),
    ),
    builder: (ctx) {
      onRegisterDismiss?.call(() {
        if (ctx.mounted) Navigator.of(ctx).pop();
      });
      final engine = ref.read(engineServiceProvider);

      return StatefulBuilder(
        builder: (ctx, setSheetState) {
          final formattedSize = formatTransferBytes(offer.totalBytes);
          final isFolder = offer.isFolderTransfer;
          final offerTitle = offer.isClipboard
              ? 'Incoming Clipboard Drop'
              : (isFolder
                  ? (offer.roots.length == 1
                      ? 'Incoming Folder'
                      : 'Incoming Folders & Files')
                  : 'Incoming Transfer');

          return SafeArea(
            child: SingleChildScrollView(
            padding: EdgeInsets.fromLTRB(24, 24, 24, 24 + MediaQuery.of(ctx).viewInsets.bottom),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                // Executable Warning Banner (§6.7, §10.3)
                if (offer.hasExecutables)
                  Container(
                    padding: const EdgeInsets.all(12),
                    margin: const EdgeInsets.only(bottom: 16),
                    decoration: BoxDecoration(
                      color: Colors.amber.shade100,
                      border: Border.all(color: Colors.amber.shade800),
                      borderRadius: BorderRadius.circular(12),
                    ),
                    child: Row(
                      children: [
                        Icon(Icons.shield_outlined, color: Colors.amber.shade900),
                        const SizedBox(width: 12),
                        Expanded(
                          child: Text(
                            'Warning: incoming transfer contains executable files or scripts. Exercise caution.',
                            style: TextStyle(
                              color: Colors.amber.shade900,
                              fontWeight: FontWeight.bold,
                              fontSize: 12,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),

                Row(
                  children: [
                    CircleAvatar(
                      backgroundColor: Theme.of(ctx).colorScheme.primary,
                      child: Icon(
                        isFolder ? Icons.folder_copy_rounded : Icons.download,
                        color: Colors.white,
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Semantics(
                            header: true,
                            child: Text(
                              offerTitle,
                              style: Theme.of(ctx).textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
                            ),
                          ),
                          Text(
                            'From: ${offer.senderName}',
                            style: const TextStyle(color: Colors.grey, fontSize: 13),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),

                const SizedBox(height: 16),

                // Manifest Summary (folder-aware #26)
                Container(
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: Theme.of(ctx).colorScheme.surfaceContainerHighest.withValues(alpha: 0.5),
                    borderRadius: BorderRadius.circular(12),
                  ),
                  child: Column(
                    children: [
                      if (isFolder && offer.roots.isNotEmpty) ...[
                        Row(
                          children: [
                            Icon(
                              Icons.folder_rounded,
                              size: 18,
                              color: Theme.of(ctx).colorScheme.primary,
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: Text(
                                offer.roots.length == 1
                                    ? offer.roots.first
                                    : offer.roots.join(', '),
                                style: const TextStyle(
                                  fontWeight: FontWeight.bold,
                                  fontSize: 14,
                                ),
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ),
                          ],
                        ),
                        const Divider(height: 16),
                      ],
                      SizedBox(
                        width: double.infinity,
                        child: Wrap(
                          alignment: WrapAlignment.spaceBetween,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          spacing: 8,
                          runSpacing: 4,
                          children: [
                            const Text('Total Size:'),
                            Wrap(
                              crossAxisAlignment: WrapCrossAlignment.center,
                              spacing: 6,
                              runSpacing: 4,
                              children: [
                                Text(formattedSize, style: const TextStyle(fontWeight: FontWeight.bold)),
                                if (!offer.isFinal)
                                  Container(
                                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                                    decoration: BoxDecoration(
                                      color: Colors.orange.shade100,
                                      borderRadius: BorderRadius.circular(8),
                                    ),
                                    child: const Text('estimating…', style: TextStyle(fontSize: 10, color: Colors.orange)),
                                  ),
                              ],
                            ),
                          ],
                        ),
                      ),
                      const SizedBox(height: 6),
                      SizedBox(
                        width: double.infinity,
                        child: Wrap(
                          alignment: WrapAlignment.spaceBetween,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          spacing: 8,
                          runSpacing: 4,
                          children: [
                            Text(isFolder ? 'Contents:' : 'Files:'),
                            Text(
                              isFolder
                                  ? '${offer.totalFiles} ${offer.totalFiles == 1 ? 'file' : 'files'} in ${offer.totalDirs} ${offer.totalDirs == 1 ? 'folder' : 'folders'}'
                                  : '${offer.totalFiles}',
                              style: const TextStyle(fontWeight: FontWeight.bold),
                            ),
                          ],
                        ),
                      ),
                      if (!isFolder) ...[
                        const Divider(height: 16),
                        Align(
                          alignment: Alignment.centerLeft,
                          child: Text(
                            'Items: ${offer.roots.join(', ')}',
                            style: const TextStyle(fontSize: 12, color: Colors.blueGrey),
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ],
                    ],
                  ),
                ),

                const SizedBox(height: 16),

                // Collision Policy Selector (§6.8, §10.3)
                Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text(ctx.l10n.offerIfFileExists),
                    const SizedBox(height: 4),
                    DropdownButton<FfiCollisionPolicy>(
                      isExpanded: true,
                      itemHeight: null,
                      value: selectedPolicy,
                      onChanged: (p) {
                        if (p != null) setSheetState(() => selectedPolicy = p);
                      },
                      items: const [
                        DropdownMenuItem(
                          value: FfiCollisionPolicy.autoRename,
                          child: Text(
                            'Auto Rename (name (1))',
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                        DropdownMenuItem(
                          value: FfiCollisionPolicy.overwrite,
                          child: Text(
                            'Overwrite',
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                        DropdownMenuItem(
                          value: FfiCollisionPolicy.skip,
                          child: Text(
                            'Skip Existing',
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ],
                    ),
                  ],
                ),

                const SizedBox(height: 20),

                // Accept / Decline Buttons (wraps cleanly on narrow/large-text viewports)
                LayoutBuilder(
                  builder: (btnCtx, btnConstraints) {
                    final l10n = btnCtx.l10n;
                    final blockBtn = OutlinedButton(
                      style: OutlinedButton.styleFrom(foregroundColor: Colors.red),
                      onPressed: () {
                        Navigator.pop(ctx);
                        engine.declineOffer(offer.session, blockPeer: true);
                      },
                      child: Text(l10n.actionBlock),
                    );
                    final declineBtn = OutlinedButton(
                      onPressed: () {
                        Navigator.pop(ctx);
                        engine.declineOffer(offer.session, blockPeer: false);
                      },
                      child: Text(l10n.actionDecline),
                    );
                    final acceptBtn = ElevatedButton(
                      style: ElevatedButton.styleFrom(
                        backgroundColor: Colors.green,
                        foregroundColor: Colors.white,
                      ),
                      onPressed: () async {
                        final (proceed, destDir) =
                            await engine.prepareReceiveDir(offer.session);
                        if (!proceed) {
                          if (ctx.mounted) {
                            ScaffoldMessenger.of(ctx).showSnackBar(
                              const SnackBar(
                                content: Text(
                                  'Allow file access to save in Downloads/StraightSend, then tap Accept again.',
                                ),
                              ),
                            );
                          }
                          return;
                        }
                        ref.read(appSettingsProvider.notifier).syncFromEngine();
                        ref.read(partialTransfersProvider.notifier).loadActiveDir();
                        if (ctx.mounted) {
                          Navigator.pop(ctx);
                        }
                        engine.acceptOffer(
                          session: offer.session,
                          destDir: destDir,
                          policy: selectedPolicy,
                        );
                      },
                      child: Text(l10n.actionAccept),
                    );
                    final stackCompact = btnConstraints.maxWidth < 380 ||
                        MediaQuery.textScalerOf(btnCtx).scale(14) >= 20;
                    if (stackCompact) {
                      return Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          acceptBtn,
                          const SizedBox(height: 8),
                          Wrap(
                            alignment: WrapAlignment.spaceBetween,
                            spacing: 8,
                            runSpacing: 8,
                            children: [
                              blockBtn,
                              declineBtn,
                            ],
                          ),
                        ],
                      );
                    }
                    return Row(
                      children: [
                        blockBtn,
                        const SizedBox(width: 8),
                        Expanded(child: declineBtn),
                        const SizedBox(width: 8),
                        Expanded(child: acceptBtn),
                      ],
                    );
                  },
                ),
                const SizedBox(height: 6),
                Align(
                  alignment: Alignment.center,
                  child: TextButton.icon(
                    icon: const Icon(Icons.notifications_off_outlined, size: 16),
                    label: const Text('Decline & Mute for this session'),
                    onPressed: () {
                      final key = offer.muteKey;
                      ref.read(mutedOfferPeersProvider.notifier).update(
                            (prev) => {...prev, key},
                          );
                      Navigator.pop(ctx);
                      engine.declineOffer(offer.session, blockPeer: false);
                      ScaffoldMessenger.of(context).showSnackBar(
                        SnackBar(
                          content: Text('Muted offers from ${offer.senderName} for this session'),
                          action: SnackBarAction(
                            label: 'Undo',
                            onPressed: () {
                              ref.read(mutedOfferPeersProvider.notifier).update(
                                    (prev) => prev.where((k) => k != key).toSet(),
                                  );
                            },
                          ),
                        ),
                      );
                    },
                  ),
                ),
              ],
            ),
          ),
          );
        },
      );
    },
  );
}

/// Shows a received Quick Text / Clipboard Drop sheet with 1-tap Copy & Open Link (#34).
Future<void> showReceivedQuickTextSheet(
  BuildContext context,
  ReceivedQuickTextEvent quickText,
) {
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    shape: const RoundedRectangleBorder(
      borderRadius: BorderRadius.vertical(top: Radius.circular(24)),
    ),
    builder: (ctx) {
      final primaryUrl = quickText.primaryUrl;
      return SafeArea(
        child: Padding(
          padding: EdgeInsets.fromLTRB(
            24,
            20,
            24,
            24 + MediaQuery.of(ctx).viewInsets.bottom,
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  CircleAvatar(
                    backgroundColor: Theme.of(ctx).colorScheme.primaryContainer,
                    child: Icon(
                      primaryUrl != null ? Icons.link_rounded : Icons.text_snippet_rounded,
                      color: Theme.of(ctx).colorScheme.onPrimaryContainer,
                    ),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          primaryUrl != null ? 'Received Link / Text' : 'Received Quick Text',
                          style: Theme.of(ctx)
                              .textTheme
                              .titleMedium
                              ?.copyWith(fontWeight: FontWeight.bold),
                        ),
                        Text(
                          quickText.autoCopied
                              ? 'From ${quickText.senderName} • Auto-copied to clipboard'
                              : 'From ${quickText.senderName}',
                          style: TextStyle(
                            fontSize: 12,
                            color: quickText.autoCopied ? Colors.green.shade700 : Colors.grey,
                          ),
                        ),
                      ],
                    ),
                  ),
                  IconButton(
                    icon: const Icon(Icons.close),
                    onPressed: () => Navigator.of(ctx).pop(),
                  ),
                ],
              ),
              const SizedBox(height: 14),
              Container(
                constraints: const BoxConstraints(maxHeight: 220),
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: Theme.of(ctx)
                      .colorScheme
                      .surfaceContainerHighest
                      .withValues(alpha: 0.6),
                  borderRadius: BorderRadius.circular(12),
                ),
                child: SingleChildScrollView(
                  child: SelectableText(
                    quickText.text,
                    style: const TextStyle(fontSize: 14, height: 1.4),
                  ),
                ),
              ),
              const SizedBox(height: 16),
              Row(
                children: [
                  Expanded(
                    child: FilledButton.icon(
                      icon: const Icon(Icons.copy_rounded, size: 18),
                      label: const Text('Copy Text'),
                      onPressed: () async {
                        await Clipboard.setData(ClipboardData(text: quickText.text));
                        if (ctx.mounted) {
                          Navigator.of(ctx).pop();
                          ScaffoldMessenger.of(context).showSnackBar(
                            const SnackBar(content: Text('Copied received text to clipboard')),
                          );
                        }
                      },
                    ),
                  ),
                  if (primaryUrl != null) ...[
                    const SizedBox(width: 10),
                    Expanded(
                      child: OutlinedButton.icon(
                        icon: const Icon(Icons.open_in_new_rounded, size: 18),
                        label: const Text('Open Link'),
                        onPressed: () async {
                          final ok = await SecureSharePlatformChannel.openUrl(primaryUrl);
                          if (ctx.mounted) {
                            Navigator.of(ctx).pop();
                            if (!ok) {
                              ScaffoldMessenger.of(context).showSnackBar(
                                const SnackBar(
                                  content: Text('Could not open link — copied to clipboard instead.'),
                                ),
                              );
                              await Clipboard.setData(ClipboardData(text: primaryUrl));
                            }
                          }
                        },
                      ),
                    ),
                  ],
                ],
              ),
            ],
          ),
        ),
      );
    },
  );
}


/// Shows a received ephemeral clipboard image/screenshot staged in `clipboard_pending/`
/// with inline preview, Open, and Save to Downloads actions.
Future<void> showReceivedClipboardMediaSheet(
  BuildContext context,
  WidgetRef ref,
  ReceivedClipboardMediaEvent media,
) {
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    shape: const RoundedRectangleBorder(
      borderRadius: BorderRadius.vertical(top: Radius.circular(24)),
    ),
    builder: (ctx) {
      final sizeLabel = formatTransferBytes(media.sizeBytes);
      return SafeArea(
        child: Padding(
          padding: EdgeInsets.fromLTRB(
            24,
            20,
            24,
            24 + MediaQuery.of(ctx).viewInsets.bottom,
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  CircleAvatar(
                    backgroundColor: Theme.of(ctx).colorScheme.primaryContainer,
                    child: Icon(
                      media.isImage
                          ? Icons.image_outlined
                          : Icons.content_paste_go_rounded,
                      color: Theme.of(ctx).colorScheme.onPrimaryContainer,
                    ),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          media.isImage
                              ? 'Received Clipboard Image'
                              : (media.itemCount > 1
                                  ? 'Received Clipboard Files'
                                  : 'Received Clipboard File'),
                          style: Theme.of(ctx)
                              .textTheme
                              .titleMedium
                              ?.copyWith(fontWeight: FontWeight.bold),
                        ),
                        Text(
                          'From ${media.senderName} • $sizeLabel (ephemeral)',
                          style: const TextStyle(fontSize: 12, color: Colors.grey),
                        ),
                      ],
                    ),
                  ),
                  IconButton(
                    icon: const Icon(Icons.close),
                    onPressed: () => Navigator.of(ctx).pop(),
                  ),
                ],
              ),
              const SizedBox(height: 14),
              if (media.isImage)
                ClipRRect(
                  borderRadius: BorderRadius.circular(12),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxHeight: 260),
                    child: Container(
                      color: Theme.of(ctx)
                          .colorScheme
                          .surfaceContainerHighest
                          .withValues(alpha: 0.5),
                      child: Image.file(
                        File(media.filePath),
                        fit: BoxFit.contain,
                        errorBuilder: (_, __, ___) => const Padding(
                          padding: EdgeInsets.all(24),
                          child: Center(
                            child: Text('Preview unavailable — use Open or Save to Downloads.'),
                          ),
                        ),
                      ),
                    ),
                  ),
                )
              else
                Container(
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(
                    color: Theme.of(ctx)
                        .colorScheme
                        .surfaceContainerHighest
                        .withValues(alpha: 0.6),
                    borderRadius: BorderRadius.circular(12),
                  ),
                  child: Row(
                    children: [
                      const Icon(Icons.insert_drive_file_outlined, size: 28),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              media.itemCount > 1
                                  ? '${media.fileName} (+${media.itemCount - 1} more)'
                                  : media.fileName,
                              style: const TextStyle(
                                fontWeight: FontWeight.w600,
                                fontSize: 14,
                              ),
                              overflow: TextOverflow.ellipsis,
                            ),
                            const SizedBox(height: 2),
                            const Text(
                              'Staged ephemerally — save to Downloads to keep permanently.',
                              style: TextStyle(fontSize: 12, color: Colors.grey),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              const SizedBox(height: 16),
              Row(
                children: [
                  Expanded(
                    child: FilledButton.icon(
                      icon: const Icon(Icons.download_rounded, size: 18),
                      label: const Text('Save to Downloads'),
                      onPressed: () async {
                        try {
                          final engine = ref.read(engineServiceProvider);
                          if (media.itemCount > 1) {
                            final rec = engine.recordForSession(media.session);
                            final srcDir = rec?.destDir ?? File(media.filePath).parent.path;
                            var savedCount = 0;
                            if (rec != null) {
                              for (final name in rec.fileNames) {
                                final f = File('$srcDir${Platform.pathSeparator}$name');
                                if (await f.exists()) {
                                  await engine.saveStagedClipboardFileToDownloads(
                                    sourcePath: f.path,
                                    preferredFileName: name,
                                  );
                                  savedCount++;
                                }
                              }
                            }
                            if (ctx.mounted) {
                              Navigator.of(ctx).pop();
                              ScaffoldMessenger.of(context).showSnackBar(
                                SnackBar(
                                  content: Text(
                                    savedCount > 0
                                        ? 'Saved $savedCount item${savedCount == 1 ? '' : 's'} to Downloads'
                                        : 'Opened staging folder',
                                  ),
                                ),
                              );
                            }
                          } else {
                            final saved = await engine.saveStagedClipboardFileToDownloads(
                              sourcePath: media.filePath,
                              preferredFileName: media.fileName,
                            );
                            if (ctx.mounted) {
                              Navigator.of(ctx).pop();
                              ScaffoldMessenger.of(context).showSnackBar(
                                SnackBar(
                                  content: Text(
                                    'Saved to ${saved.split(Platform.pathSeparator).last}',
                                  ),
                                ),
                              );
                            }
                          }
                        } catch (e) {
                          if (ctx.mounted) {
                            ScaffoldMessenger.of(context).showSnackBar(
                              SnackBar(
                                content: Text('Could not save item: $e'),
                                backgroundColor: Colors.red,
                              ),
                            );
                          }
                        }
                      },
                    ),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: OutlinedButton.icon(
                      icon: const Icon(Icons.open_in_new_rounded, size: 18),
                      label: const Text('Open'),
                      onPressed: () async {
                        if (media.itemCount > 1) {
                          await SecureSharePlatformChannel.openFolder(
                            File(media.filePath).parent.path,
                          );
                        } else if (await Directory(media.filePath).exists()) {
                          await SecureSharePlatformChannel.openFolder(media.filePath);
                        } else {
                          await SecureSharePlatformChannel.openFile(media.filePath);
                        }
                        if (ctx.mounted) {
                          Navigator.of(ctx).pop();
                        }
                      },
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      );
    },
  );
}
