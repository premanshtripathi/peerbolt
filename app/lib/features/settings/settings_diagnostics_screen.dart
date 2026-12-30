// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'package:file_picker/file_picker.dart';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:qr_flutter/qr_flutter.dart';
import '../../bridge_generated/models.dart';
import '../../core/app_theme.dart';
import '../../core/brand_config.dart';
import '../../l10n/l10n.dart';
import '../onboarding/onboarding_wizard_screen.dart';
import '../../core/update_checker.dart';
import '../../core/diagnostics_export.dart';
import '../../core/engine_controller.dart';
import '../../core/linux_firewall_helper.dart';
import '../../core/windows_firewall_helper.dart';
import '../../native_channels/platform_channels.dart';
import '../../core/speed_units.dart';

/// Settings, Device Identity, Receive Folder, and Diagnostics Screen (§9.5, §10.2).
class SettingsDiagnosticsScreen extends ConsumerStatefulWidget {
  const SettingsDiagnosticsScreen({super.key});

  @override
  ConsumerState<SettingsDiagnosticsScreen> createState() =>
      _SettingsDiagnosticsScreenState();
}

class _SettingsDiagnosticsScreenState
    extends ConsumerState<SettingsDiagnosticsScreen>
    with WidgetsBindingObserver {
  bool? _hasStoragePerm;
  bool? _hasNotifPerm;
  bool _checkingUpdates = false;

  @override
  void initState() {
    super.initState();
    if (Platform.isAndroid) {
      WidgetsBinding.instance.addObserver(this);
      unawaited(_refreshStoragePerm());
    }
  }

  @override
  void dispose() {
    if (Platform.isAndroid) {
      WidgetsBinding.instance.removeObserver(this);
    }
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed && Platform.isAndroid) {
      unawaited(_refreshStoragePerm());
    }
  }

  bool _allFilesAccessBuildEnabled = false;

  Future<void> _refreshStoragePerm() async {
    final allFilesBuild = await PeerBoltPlatformChannel.isAllFilesAccessBuildEnabled();
    final granted = await PeerBoltPlatformChannel.hasStoragePermission();
    final hasNotif = await PeerBoltPlatformChannel.hasNotificationPermission();
    _allFilesAccessBuildEnabled = allFilesBuild;
    if (granted) {
      final migrated = await ref
          .read(engineServiceProvider)
          .refreshAndroidStorageDirectoryIfNeeded();
      if (migrated && mounted) {
        ref.read(appSettingsProvider.notifier).syncFromEngine();
        ref.read(partialTransfersProvider.notifier).loadActiveDir();
      }
    }
    if (mounted) {
      setState(() {
      _hasStoragePerm = granted;
      _hasNotifPerm = hasNotif;
    });
    }
  }

  Future<void> _editDeviceName(String currentName) async {
    final controller = TextEditingController(text: currentName);
    final newName = await showDialog<String>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(ctx.l10n.settingsRenameDeviceTitle),
        content: TextField(
          controller: controller,
          autofocus: true,
          maxLength: 48,
          decoration: InputDecoration(
            labelText: ctx.l10n.settingsDeviceNameLabel,
            hintText: ctx.l10n.settingsDeviceNameHint,
            border: const OutlineInputBorder(),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: Text(ctx.l10n.actionCancel),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(ctx, controller.text.trim()),
            child: Text(ctx.l10n.actionSave),
          ),
        ],
      ),
    );
    controller.dispose();

    if (newName == null || newName.isEmpty || newName == currentName) return;

    final appliedNow = await ref
        .read(appSettingsProvider.notifier)
        .update(deviceName: newName);
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(
          appliedNow
              ? 'Device renamed to "$newName" (broadcast updated)'
              : 'Device name saved — will apply once active transfers finish',
        ),
      ),
    );
  }

  Future<void> _pickReceiveFolder() async {
    if (Platform.isAndroid && _allFilesAccessBuildEnabled) {
      final hasPerm = await PeerBoltPlatformChannel.hasStoragePermission();
      if (!hasPerm) {
        await PeerBoltPlatformChannel.requestStoragePermission();
        await _refreshStoragePerm();
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Text(context.l10n.settingsEnableAllFilesFirst),
            ),
          );
        }
        return;
      }
    }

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
    if (picked == null || picked.isEmpty) {
      if (mounted && Platform.isAndroid) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(context.l10n.settingsNoFolderSelected),
          ),
        );
      }
      return;
    }

    try {
      final appliedNow = await ref
          .read(appSettingsProvider.notifier)
          .update(
            downloadDir: picked,
            downloadDirBookmark: bookmark,
            clearDownloadDirBookmark: bookmark == null,
          );
      ref.read(partialTransfersProvider.notifier).loadForDir(picked);
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            appliedNow
                ? 'Receive folder set to $picked'
                : 'Receive folder saved — will apply to new transfers',
          ),
        ),
      );
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(context.l10n.settingsCouldNotUseFolder('$e')),
          backgroundColor: Colors.red,
        ),
      );
    }
  }

  Future<String> _detectFirewallSummary() async {
    if (Platform.isWindows) {
      final status = await WindowsFirewallHelper.checkStatus();
      return 'windows_defender:${status.name}';
    }
    if (Platform.isLinux) {
      final hint = LinuxFirewallHint.detectPreferred();
      return 'linux:${hint.toolName}';
    }
    if (Platform.isMacOS) return 'macos:app_sandbox_local_network';
    if (Platform.isAndroid) return 'android:local_network';
    return 'unknown';
  }

  void _showPrivacyPolicyDialog() {
    showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(ctx.l10n.settingsPrivacyPolicyDialogTitle(BrandConfig.appName)),
        content: SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                ctx.l10n.privacySection1Title,
                style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
              ),
              const SizedBox(height: 4),
              Text(
                ctx.l10n.privacySection1Body,
                style: const TextStyle(fontSize: 12.5),
              ),
              const SizedBox(height: 12),
              Text(
                ctx.l10n.privacySection2Title,
                style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
              ),
              const SizedBox(height: 4),
              Text(
                ctx.l10n.privacySection2Body,
                style: const TextStyle(fontSize: 12.5),
              ),
              const SizedBox(height: 12),
              Text(
                ctx.l10n.privacySection3Title,
                style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
              ),
              const SizedBox(height: 4),
              Text(
                ctx.l10n.privacySection3Body,
                style: const TextStyle(fontSize: 12.5),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () {
              unawaited(PeerBoltPlatformChannel.openUrl(ref.read(engineServiceProvider).effectivePrivacyPolicyUrl));
              Navigator.of(ctx).pop();
            },
            child: Text(ctx.l10n.settingsOpenWebPolicy),
          ),
          FilledButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text(ctx.l10n.actionClose),
          ),
        ],
      ),
    );
  }

  Future<void> _runManualUpdateCheck() async {
    if (_checkingUpdates) return;
    setState(() => _checkingUpdates = true);
    final result = await ref
        .read(engineServiceProvider)
        .checkForUpdates(manual: true);
    if (!mounted) return;
    setState(() => _checkingUpdates = false);

    await showDialog<void>(
      context: context,
      builder: (ctx) {
        if (result.status == UpdateCheckStatus.compiledOut) {
          return AlertDialog(
            title: Text(ctx.l10n.updateCheckDisabledTitle),
            content: Text(ctx.l10n.updateCheckDisabledBody),
            actions: [
              FilledButton(
                onPressed: () => Navigator.of(ctx).pop(),
                child: Text(ctx.l10n.actionClose),
              ),
            ],
          );
        }

        if (result.hasUpdate && result.manifest != null) {
          final m = result.manifest!;
          final url = result.resolveDownloadUrl();
          final badgeColor = switch (result.effectiveUrgency) {
            UpdateUrgency.security => Colors.red,
            UpdateUrgency.recommended => Colors.orange,
            UpdateUrgency.info => Colors.indigo,
          };
          return AlertDialog(
            title: Row(
              children: [
                Icon(
                  result.effectiveUrgency == UpdateUrgency.security
                      ? Icons.security_update_warning_rounded
                      : Icons.system_update_alt_rounded,
                  color: badgeColor,
                ),
                const SizedBox(width: 8),
                Expanded(child: Text(result.effectiveUrgency.label)),
              ],
            ),
            content: SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    ctx.l10n.updateLatestInstalled(m.latestVersion, result.currentVersion),
                    style: const TextStyle(fontWeight: FontWeight.bold),
                  ),
                  if (result.belowMinRecommended && m.minRecommendedVersion != null) ...[
                    const SizedBox(height: 6),
                    Text(
                      ctx.l10n.updateMinRecommended(m.minRecommendedVersion!),
                      style: TextStyle(color: badgeColor, fontSize: 12.5, fontWeight: FontWeight.w600),
                    ),
                  ],
                  if (m.message.isNotEmpty) ...[
                    const SizedBox(height: 10),
                    Text(m.message, style: const TextStyle(fontSize: 13)),
                  ],
                  if (m.changelog.isNotEmpty) ...[
                    const SizedBox(height: 10),
                    Text(
                      ctx.l10n.updateWhatsNew,
                      style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 12.5),
                    ),
                    const SizedBox(height: 4),
                    for (final item in m.changelog)
                      Padding(
                        padding: const EdgeInsets.only(bottom: 3),
                        child: Text('• $item', style: const TextStyle(fontSize: 12.5)),
                      ),
                  ],
                ],
              ),
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(ctx).pop(),
                child: Text(ctx.l10n.actionLater),
              ),
              FilledButton.icon(
                icon: const Icon(Icons.open_in_new, size: 16),
                label: Text(ctx.l10n.updateDownloadAction),
                onPressed: () {
                  unawaited(PeerBoltPlatformChannel.openUrl(url));
                  Navigator.of(ctx).pop();
                },
              ),
            ],
          );
        }

        if (result.status == UpdateCheckStatus.upToDate) {
          return AlertDialog(
            title: Row(
              children: [
                const Icon(Icons.check_circle_outline, color: Colors.green),
                const SizedBox(width: 8),
                Flexible(child: Text(ctx.l10n.updateUpToDateTitle)),
              ],
            ),
            content: Text(
              ctx.l10n.updateUpToDateBody(BrandConfig.appName, result.currentVersion),
            ),
            actions: [
              FilledButton(
                onPressed: () => Navigator.of(ctx).pop(),
                child: Text(ctx.l10n.actionOk),
              ),
            ],
          );
        }

        return AlertDialog(
          title: Row(
            children: [
              const Icon(Icons.cloud_off_outlined, color: Colors.blueGrey),
              const SizedBox(width: 8),
              Flexible(child: Text(ctx.l10n.updateCheckUnavailableTitle)),
            ],
          ),
          content: Text(
            result.errorDetail ??
                ctx.l10n.updateCheckUnavailableBody(BrandConfig.updatesManifestUrl),
          ),
          actions: [
            FilledButton(
              onPressed: () => Navigator.of(ctx).pop(),
              child: Text(ctx.l10n.actionClose),
            ),
          ],
        );
      },
    );
  }

  Future<void> _reportIssueWithDiagnostics() async {
    final engine = ref.read(engineServiceProvider);
    final fwStatus = await _detectFirewallSummary();
    final report = await engine.buildSanitizedDiagnosticsReport(
      firewallStatus: fwStatus,
    );
    final formattedJson = const JsonEncoder.withIndent('  ').convert(report);
    await Clipboard.setData(ClipboardData(text: formattedJson));

    final appInfo = report['app'] is Map ? report['app'] as Map : const {};
    final envInfo = report['environment'] is Map ? report['environment'] as Map : const {};
    final issueUrl = DiagnosticsExporter.buildGitHubIssueUrl(
      baseIssueUrl: engine.effectiveIssueTrackerUrl,
      appName: BrandConfig.appName,
      appVersion: (appInfo['version'] as String?) ?? BrandConfig.appVersion,
      platform: Platform.operatingSystem,
      osVersion: envInfo['os_version'] as String?,
      cryptoBackend: envInfo['crypto_backend'] as String?,
    );

    final opened = await PeerBoltPlatformChannel.openUrl(issueUrl);
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(
          opened
              ? 'Sanitized diagnostics copied — paste into the opened GitHub issue.'
              : 'Sanitized diagnostics copied. Open ${engine.effectiveIssueTrackerUrl} to report.',
        ),
      ),
    );
  }

  void _showDiagnosticsModal() async {
    final engine = ref.read(engineServiceProvider);
    final fwStatus = await _detectFirewallSummary();
    final report = await engine.buildSanitizedDiagnosticsReport(
      firewallStatus: fwStatus,
    );

    final formattedJson = const JsonEncoder.withIndent('  ').convert(report);
    if (!mounted) return;

    showModalBottomSheet(
      context: context,
      isScrollControlled: true,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
      ),
      builder: (ctx) => DraggableScrollableSheet(
        initialChildSize: 0.72,
        maxChildSize: 0.95,
        minChildSize: 0.4,
        expand: false,
        builder: (ctx, scrollController) => SafeArea(child: Padding(
          padding: const EdgeInsets.all(16.0),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  Expanded(
                    child: Text(
                      context.l10n.diagnosticsModalTitle,
                      style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 16),
                    ),
                  ),
                  IconButton(
                    icon: const Icon(Icons.save_alt_rounded),
                    tooltip: context.l10n.diagnosticsSaveJson,
                    onPressed: () async {
                      try {
                        final dir = engine.activeDownloadDir.isNotEmpty
                            ? engine.activeDownloadDir
                            : Directory.systemTemp.path;
                        final savedPath = await DiagnosticsExporter.saveReportToDirectory(
                          report: report,
                          destDir: dir,
                        );
                        if (mounted) {
                          ScaffoldMessenger.of(context).showSnackBar(
                            SnackBar(
                              content: Text(
                                context.l10n.diagnosticsSavedFile(
                                  savedPath.split(Platform.pathSeparator).last,
                                ),
                              ),
                            ),
                          );
                        }
                      } catch (e) {
                        if (mounted) {
                          ScaffoldMessenger.of(context).showSnackBar(
                            SnackBar(
                              content: Text(context.l10n.diagnosticsSaveFailed(formatUserFacingError(e, l10n: context.l10n))),
                              backgroundColor: Colors.red,
                            ),
                          );
                        }
                      }
                    },
                  ),
                  IconButton(
                    icon: const Icon(Icons.copy),
                    tooltip: context.l10n.diagnosticsCopyTooltip,
                    onPressed: () {
                      Clipboard.setData(ClipboardData(text: formattedJson));
                      ScaffoldMessenger.of(context).showSnackBar(
                        SnackBar(
                          content: Text(context.l10n.diagnosticsCopied),
                        ),
                      );
                    },
                  ),
                  IconButton(
                    icon: const Icon(Icons.bug_report_outlined),
                    tooltip: context.l10n.diagnosticsReportGitHubTooltip,
                    onPressed: _reportIssueWithDiagnostics,
                  ),
                ],
              ),
              Text(
                context.l10n.diagnosticsModalDescription,
                style: const TextStyle(fontSize: 12, color: Colors.grey),
              ),
              const Divider(),
              Expanded(
                child: Container(
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.04),
                    borderRadius: BorderRadius.circular(8),
                  ),
                  child: SingleChildScrollView(
                    controller: scrollController,
                    child: SelectableText(
                      formattedJson,
                      style:
                          const TextStyle(fontFamily: 'monospace', fontSize: 12),
                    ),
                  ),
                ),
              ),
            ],
          ),
        )),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final settings = ref.watch(appSettingsProvider);
    final isCustomDir = settings.defaultDownloadDir.isNotEmpty &&
        settings.downloadDir != settings.defaultDownloadDir;

    final hPad = pbResponsiveHorizontalPadding(context, maxContentWidth: 860, minPadding: 16);
    return Scaffold(
      backgroundColor: context.pbColors.hasAmbientBackdrop ? Colors.transparent : null,
      appBar: AppBar(
        title: Text(context.l10n.settingsTitle),
      ),
      body: ListView(
        padding: EdgeInsets.symmetric(horizontal: hPad, vertical: 16),
        children: [
          // Device Identity & Receive Storage
          Text(
            context.l10n.settingsSectionDeviceStorage,
            style: Theme.of(context)
                .textTheme
                .titleMedium
                ?.copyWith(fontWeight: FontWeight.bold),
          ),
          const SizedBox(height: 8),
          Card(
            child: Column(
              children: [
                ListTile(
                  leading: const Icon(Icons.devices_rounded),
                  title: Text(context.l10n.settingsDeviceNameLabel),
                  subtitle: Text(
                    settings.deviceName.isNotEmpty
                        ? settings.deviceName
                        : 'Loading...',
                  ),
                  trailing: TextButton.icon(
                    icon: const Icon(Icons.edit, size: 18),
                    label: Text(context.l10n.settingsRenameAction),
                    onPressed: () => _editDeviceName(settings.deviceName),
                  ),
                ),
                const Divider(height: 1),
                Builder(
                  builder: (context) {
                    final peerIdHex = ref.read(engineServiceProvider).localPeerIdHex;
                    final shortId = peerIdHex.isNotEmpty
                        ? PeerBoltEngineService.formatShortPeerId(peerIdHex)
                        : 'Initializing...';
                    return ListTile(
                      leading: const Icon(Icons.fingerprint_rounded),
                      title: Text(context.l10n.settingsDevicePeerIdTitle),
                      subtitle: Text(
                        peerIdHex.isNotEmpty ? '$shortId  ($peerIdHex)' : shortId,
                        style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
                        overflow: TextOverflow.ellipsis,
                      ),
                      trailing: IconButton(
                        icon: const Icon(Icons.copy, size: 18),
                        tooltip: context.l10n.settingsCopyPeerIdTooltip,
                        onPressed: peerIdHex.isEmpty
                            ? null
                            : () {
                                Clipboard.setData(ClipboardData(text: peerIdHex));
                                ScaffoldMessenger.of(context).showSnackBar(
                                  SnackBar(content: Text(context.l10n.settingsCopiedPeerId(shortId))),
                                );
                              },
                      ),
                    );
                  },
                ),
                const Divider(height: 1),
                ListTile(
                  leading: const Icon(Icons.folder_special_outlined),
                  title: Text(context.l10n.settingsReceiveFolderTitle),
                  subtitle: Text(
                    settings.downloadDir.isNotEmpty
                        ? PeerBoltEngineService.formatDisplayDownloadDir(settings.downloadDir)
                        : 'Loading...',
                    style: const TextStyle(fontSize: 12),
                  ),
                  trailing: FilledButton.tonal(
                    onPressed: _pickReceiveFolder,
                    child: Text(context.l10n.settingsChangeAction),
                  ),
                ),
                if (isCustomDir)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                    child: Align(
                      alignment: Alignment.centerRight,
                      child: TextButton(
                        onPressed: () async {
                          await ref
                              .read(appSettingsProvider.notifier)
                              .resetDownloadDir();
                          ref
                              .read(partialTransfersProvider.notifier)
                              .loadActiveDir();
                        },
                        child: Text(context.l10n.settingsResetDownloads),
                      ),
                    ),
                  ),
                if (Platform.isAndroid) ...[
                  if (_allFilesAccessBuildEnabled) ...[
                    const Divider(height: 1),
                    ListTile(
                      leading: Icon(
                        _hasStoragePerm == true
                            ? Icons.verified_user_outlined
                            : Icons.warning_amber_rounded,
                        color:
                            _hasStoragePerm == true ? Colors.green : Colors.orange,
                      ),
                      title: Text(context.l10n.settingsAllFilesAccessTitle),
                      subtitle: Text(
                        _hasStoragePerm == true
                            ? context.l10n.settingsAllFilesGranted
                            : context.l10n.settingsAllFilesRequired,
                        style: const TextStyle(fontSize: 12),
                      ),
                      trailing: _hasStoragePerm == true
                          ? const Icon(Icons.check, color: Colors.green)
                          : TextButton(
                              onPressed: () async {
                                await PeerBoltPlatformChannel
                                    .requestStoragePermission();
                                await _refreshStoragePerm();
                              },
                              child: Text(context.l10n.settingsGrantAction),
                            ),
                    ),
                  ],
                  const Divider(height: 1),
                  ListTile(
                    leading: Icon(
                      _hasNotifPerm == true
                          ? Icons.notifications_active_outlined
                          : Icons.notifications_off_outlined,
                      color:
                          _hasNotifPerm == true ? Colors.green : Colors.orange,
                    ),
                    title: Text(context.l10n.settingsNotificationsTitle),
                    subtitle: Text(
                      _hasNotifPerm == true
                          ? context.l10n.settingsNotificationsGranted
                          : context.l10n.settingsNotificationsRequired,
                      style: const TextStyle(fontSize: 12),
                    ),
                    trailing: _hasNotifPerm == true
                        ? const Icon(Icons.check, color: Colors.green)
                        : TextButton(
                            onPressed: () async {
                              await PeerBoltPlatformChannel
                                  .requestNotificationPermission();
                              await _refreshStoragePerm();
                            },
                            child: Text(context.l10n.settingsGrantAction),
                          ),
                  ),
                ],
              ],
            ),
          ),

          const Divider(height: 32),

          // File Conflict Policy
          Text(
            context.l10n.settingsSectionConflictPolicy,
            style: Theme.of(context)
                .textTheme
                .titleMedium
                ?.copyWith(fontWeight: FontWeight.bold),
          ),
          const SizedBox(height: 8),
          RadioGroup<FfiCollisionPolicy>(
            groupValue: settings.collisionPolicy,
            onChanged: (val) {
              if (val != null) {
                ref
                    .read(appSettingsProvider.notifier)
                    .update(collisionPolicy: val);
              }
            },
            child: Column(
              children: [
                RadioListTile<FfiCollisionPolicy>(
                  title: Text(context.l10n.settingsConflictAutoRenameTitle),
                  subtitle: Text(context.l10n.settingsConflictAutoRenameSubtitle),
                  value: FfiCollisionPolicy.autoRename,
                ),
                RadioListTile<FfiCollisionPolicy>(
                  title: Text(context.l10n.settingsConflictSkipTitle),
                  subtitle: Text(context.l10n.settingsConflictSkipSubtitle),
                  value: FfiCollisionPolicy.skip,
                ),
                RadioListTile<FfiCollisionPolicy>(
                  title: Text(context.l10n.settingsConflictOverwriteTitle),
                  subtitle: Text(context.l10n.settingsConflictOverwriteSubtitle),
                  value: FfiCollisionPolicy.overwrite,
                ),
              ],
            ),
          ),
          if (settings.collisionPolicy == FfiCollisionPolicy.overwrite) ...[
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: Theme.of(context).colorScheme.errorContainer.withValues(alpha: 0.45),
                borderRadius: BorderRadius.circular(10),
                border: Border.all(
                  color: Theme.of(context).colorScheme.error.withValues(alpha: 0.5),
                ),
              ),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Icon(
                    Icons.warning_amber_rounded,
                    size: 20,
                    color: Theme.of(context).colorScheme.error,
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Text(
                      context.l10n.settingsConflictOverwriteWarning,
                      style: Theme.of(context).textTheme.bodySmall?.copyWith(
                            color: Theme.of(context).colorScheme.onErrorContainer,
                          ),
                    ),
                  ),
                ],
              ),
            ),
          ],

          const Divider(height: 32),

          // Speed Units (#41b / B5)
          Text(
            context.l10n.settingsSectionSpeedUnits,
            style: Theme.of(context)
                .textTheme
                .titleMedium
                ?.copyWith(fontWeight: FontWeight.bold),
          ),
          const SizedBox(height: 8),
          SegmentedButton<SpeedUnit>(
            segments: const [
              ButtonSegment<SpeedUnit>(
                value: SpeedUnit.mbPerSec,
                label: Text('MB/s'),
              ),
              ButtonSegment<SpeedUnit>(
                value: SpeedUnit.mibPerSec,
                label: Text('MiB/s'),
              ),
              ButtonSegment<SpeedUnit>(
                value: SpeedUnit.mbps,
                label: Text('Mbps'),
              ),
            ],
            selected: {settings.speedUnit},
            onSelectionChanged: (selection) {
              if (selection.isNotEmpty) {
                ref
                    .read(appSettingsProvider.notifier)
                    .update(speedUnit: selection.first);
              }
            },
          ),
          const SizedBox(height: 6),
          Text(
            settings.speedUnit.description,
            style: Theme.of(context).textTheme.bodySmall?.copyWith(
                  color: Theme.of(context).colorScheme.onSurfaceVariant,
                ),
          ),

          const Divider(height: 32),

          // Link Preferences
          Text(
            context.l10n.settingsSectionLinkPrefs,
            style: Theme.of(context)
                .textTheme
                .titleMedium
                ?.copyWith(fontWeight: FontWeight.bold),
          ),
          const SizedBox(height: 8),
          RadioGroup<String>(
            groupValue: settings.linkPreference,
            onChanged: (val) {
              if (val != null) {
                ref
                    .read(appSettingsProvider.notifier)
                    .update(linkPreference: val);
              }
            },
            child: Column(
              children: [
                RadioListTile<String>(
                  title: Text(context.l10n.settingsLinkAllTitle),
                  subtitle: Text(context.l10n.settingsLinkAllSubtitle),
                  value: 'all',
                ),
                RadioListTile<String>(
                  title: Text(context.l10n.settingsLinkPreferWiredTitle),
                  subtitle: Text(context.l10n.settingsLinkPreferWiredSubtitle),
                  value: 'prefer_wired',
                ),
                RadioListTile<String>(
                  title: Text(context.l10n.settingsLinkWiredOnlyTitle),
                  subtitle: Text(context.l10n.settingsLinkWiredOnlySubtitle),
                  value: 'wired_only',
                ),
              ],
            ),
          ),

          const Divider(height: 32),

          // Privacy & Logging
          Text(
            context.l10n.settingsSectionPrivacyLogging,
            style: Theme.of(context)
                .textTheme
                .titleMedium
                ?.copyWith(fontWeight: FontWeight.bold),
          ),
          if (Platform.isLinux || Platform.isWindows || Platform.isMacOS) ...[
            SwitchListTile(
              title: Text(context.l10n.settingsTrayTitle),
              subtitle: Text(
                Platform.isLinux &&
                        settings.minimizeToTray &&
                        !ref.read(engineServiceProvider).systemTrayAvailable
                    ? context.l10n.settingsTrayUnavailable
                    : context.l10n.settingsTraySubtitle,
              ),
              value: settings.minimizeToTray,
              onChanged: (val) => ref
                  .read(appSettingsProvider.notifier)
                  .update(minimizeToTray: val),
            ),
            SwitchListTile(
              title: Text(context.l10n.settingsLaunchAtLoginTitle),
              subtitle: Text(context.l10n.settingsLaunchAtLoginSubtitle),
              value: settings.launchAtLogin,
              onChanged: (val) => ref
                  .read(appSettingsProvider.notifier)
                  .update(launchAtLogin: val),
            ),
          ],
          SwitchListTile(
            title: Text(context.l10n.settingsAutoClearClipboardTitle),
            subtitle: Text(
              settings.clipboardAutoClearSeconds > 0
                  ? context.l10n.settingsAutoClearClipboardActive(
                      settings.clipboardAutoClearSeconds,
                    )
                  : context.l10n.settingsAutoClearClipboardInactive,
            ),
            value: settings.clipboardAutoClearSeconds > 0,
            onChanged: (val) => ref.read(appSettingsProvider.notifier).update(
                  clipboardAutoClearSeconds: val ? 60 : 0,
                ),
          ),
          if (settings.clipboardAutoClearSeconds > 0)
            Padding(
              padding: const EdgeInsets.only(left: 16, right: 16, bottom: 8),
              child: Wrap(
                spacing: 8,
                children: [30, 60, 120].map((secs) {
                  return ChoiceChip(
                    label: Text('${secs}s'),
                    selected: settings.clipboardAutoClearSeconds == secs,
                    onSelected: (_) => ref
                        .read(appSettingsProvider.notifier)
                        .update(clipboardAutoClearSeconds: secs),
                  );
                }).toList(),
              ),
            ),
          if (Platform.isAndroid)
            SwitchListTile(
              title: Text(context.l10n.settingsDimScreenTitle),
              subtitle: Text(context.l10n.settingsDimScreenSubtitle),
              value: settings.dimScreenWhileTransferring,
              onChanged: (val) => ref
                  .read(appSettingsProvider.notifier)
                  .update(dimScreenWhileTransferring: val),
            ),
          SwitchListTile(
            title: Text(context.l10n.settingsUnredactedLogTitle),
            subtitle: Text(context.l10n.settingsUnredactedLogSubtitle),
            value: settings.unredactedLogging,
            onChanged: (val) => ref
                .read(appSettingsProvider.notifier)
                .update(unredactedLogging: val),
          ),
          Builder(
            builder: (context) {
              final compiledOut =
                  BrandConfig.telemetryCompiledOut ||
                  ref.read(engineServiceProvider).isTelemetryCompiledOut;
              return SwitchListTile(
                title: Text(context.l10n.settingsAnonymousStatsTitle),
                subtitle: Text(
                  compiledOut
                      ? context.l10n.settingsStatsCompiledOut
                      : context.l10n.settingsStatsSubtitle,
                ),
                value: !compiledOut && settings.anonymousStatsEnabled,
                onChanged: compiledOut
                    ? null
                    : (val) => ref.read(appSettingsProvider.notifier).update(
                          anonymousStatsEnabled: val,
                          anonymousStatsPromptDismissed: true,
                        ),
              );
            },
          ),
          PeerBoltThemeGallery(
            selectedThemeId: settings.themeMode,
            onSelect: (id) {
              ref.read(appSettingsProvider.notifier).update(themeMode: id);
            },
          ),
          Card(
            child: ListTile(
              leading: const Icon(Icons.translate_rounded, color: Colors.deepPurple),
              title: Text(context.l10n.settingsLanguageTitle),
              subtitle: Text(
                switch (settings.localeCode) {
                  'en' => context.l10n.settingsLanguageEnglish,
                  'hi' => context.l10n.settingsLanguageHindi,
                  _ => context.l10n.settingsLanguageSystem,
                },
                style: const TextStyle(fontSize: 12),
              ),
              trailing: PeerBoltDropdownButton<String>(
                value: const {'system', 'en', 'hi'}.contains(settings.localeCode)
                    ? settings.localeCode
                    : 'system',
                underline: const SizedBox.shrink(),
                items: [
                  DropdownMenuItem(
                    value: 'system',
                    child: Text(context.l10n.settingsLanguageSystem),
                  ),
                  DropdownMenuItem(
                    value: 'en',
                    child: Text(context.l10n.settingsLanguageEnglish),
                  ),
                  DropdownMenuItem(
                    value: 'hi',
                    child: Text(context.l10n.settingsLanguageHindi),
                  ),
                ],
                onChanged: (val) {
                  if (val != null) {
                    ref.read(appSettingsProvider.notifier).update(localeCode: val);
                  }
                },
              ),
            ),
          ),
          Card(
            child: ListTile(
              leading: const Icon(Icons.checklist_rtl_rounded, color: Colors.blue),
              title: Text(context.l10n.settingsSetupWizardTitle),
              subtitle: Text(
                context.l10n.settingsSetupWizardSubtitle,
                style: const TextStyle(fontSize: 12),
              ),
              trailing: const Icon(Icons.chevron_right),
              onTap: () {
                final cur = ref.read(appSettingsProvider);
                Navigator.of(context).push(
                  MaterialPageRoute<void>(
                    builder: (routeCtx) => OnboardingWizardScreen(
                      initialDeviceName: cur.deviceName,
                      initialDownloadDir: cur.downloadDir,
                      adapter: OnboardingPlatformAdapter.live(
                        onDesktopFolderPicked: (path, {bookmark}) async {
                          await ref.read(appSettingsProvider.notifier).update(
                                downloadDir: path,
                                downloadDirBookmark: bookmark,
                                clearDownloadDirBookmark: bookmark == null,
                              );
                        },
                      ),
                      onRefreshAndroidDownloadDir: () async {
                        final migrated = await ref
                            .read(engineServiceProvider)
                            .refreshAndroidStorageDirectoryIfNeeded();
                        if (migrated) {
                          ref.read(appSettingsProvider.notifier).syncFromEngine();
                        }
                        return ref.read(appSettingsProvider).downloadDir;
                      },
                      onComplete: ({required deviceName, required skipped}) async {
                        await ref.read(appSettingsProvider.notifier).update(
                              deviceName: deviceName,
                              onboardingCompleted: true,
                            );
                        if (routeCtx.mounted) {
                          Navigator.of(routeCtx).pop();
                        }
                      },
                    ),
                  ),
                );
              },
            ),
          ),
          Card(
            child: ListTile(
              leading: const Icon(Icons.privacy_tip_outlined, color: Colors.indigo),
              title: Text(context.l10n.settingsPrivacyPolicyTitle),
              subtitle: Text(
                context.l10n.settingsPrivacyPolicySubtitle(BrandConfig.siteDomain),
                style: const TextStyle(fontSize: 12),
              ),
              trailing: const Icon(Icons.chevron_right),
              onTap: _showPrivacyPolicyDialog,
            ),
          ),
          Card(
            child: ListTile(
              leading: const Icon(Icons.qr_code_2, color: Colors.teal),
              title: Text(context.l10n.settingsShareAppLinkTitle),
              subtitle: Text(
                context.l10n.settingsShareAppLinkSubtitle(BrandConfig.siteDomain),
                style: const TextStyle(fontSize: 12),
              ),
              trailing: const Icon(Icons.chevron_right),
              onTap: () => showShareAppLinkDialog(
                context,
                downloadsUrl: ref.read(engineServiceProvider).effectiveDownloadsUrl,
              ),
            ),
          ),
          Card(
            child: ListTile(
              leading: const Icon(Icons.description_outlined, color: Colors.blueGrey),
              title: Text(context.l10n.settingsOpenSourceLicensesTitle),
              subtitle: Text(
                context.l10n.settingsLicensesSubtitle(
                  BrandConfig.appName,
                  BrandConfig.appVersion,
                ),
                style: const TextStyle(fontSize: 12),
              ),
              trailing: const Icon(Icons.chevron_right),
              onTap: () => showAppLicensesPage(context),
            ),
          ),
          const SizedBox(height: 8),
          Builder(
            builder: (context) {
              const updateCompiledOut = BrandConfig.updateCheckCompiledOut;
              return SwitchListTile(
                title: Text(context.l10n.settingsAutoUpdateTitle),
                subtitle: Text(
                  updateCompiledOut
                      ? context.l10n.settingsAutoUpdateCompiledOut
                      : context.l10n.settingsAutoUpdateSubtitle,
                ),
                value: !updateCompiledOut && settings.autoUpdateCheckEnabled,
                onChanged: updateCompiledOut
                    ? null
                    : (val) => ref.read(appSettingsProvider.notifier).update(
                          autoUpdateCheckEnabled: val,
                        ),
              );
            },
          ),
          Card(
            child: ListTile(
              leading: _checkingUpdates
                  ? const SizedBox(
                      width: 24,
                      height: 24,
                      child: CircularProgressIndicator(strokeWidth: 2.2),
                    )
                  : const Icon(Icons.system_update_alt_rounded, color: Colors.teal),
              title: Text(context.l10n.settingsCheckUpdatesTitle),
              subtitle: Text(
                BrandConfig.updateCheckCompiledOut
                    ? context.l10n.settingsCheckUpdatesManaged(BrandConfig.appVersion)
                    : context.l10n.settingsCheckUpdatesInstalled(
                        BrandConfig.appVersion,
                        BrandConfig.siteDomain,
                      ),
                style: const TextStyle(fontSize: 12),
              ),
              trailing: const Icon(Icons.chevron_right),
              onTap: _checkingUpdates ? null : _runManualUpdateCheck,
            ),
          ),
          const SizedBox(height: 12),
          Builder(
            builder: (context) {
              final engine = ref.read(engineServiceProvider);
              final hwActive = engine.hardwareKeyWrapActive;
              final hasWrapped = engine.hasWrappedIdentityKeyFile;
              return Card(
                child: ListTile(
                  leading: Icon(
                    hwActive ? Icons.verified_user_rounded : Icons.vpn_key_outlined,
                    color: hwActive ? Colors.green : Colors.blueGrey,
                  ),
                  title: Text(context.l10n.settingsIdentityKeyTitle),
                  subtitle: Text(
                    hwActive
                        ? context.l10n.settingsKeyWrapActive(
                              Platform.isAndroid
                                  ? 'Android Keystore AES-256-GCM'
                                  : Platform.isWindows
                                      ? 'Windows DPAPI'
                                      : Platform.isLinux
                                          ? 'Linux Secret Service (libsecret)'
                                          : 'macOS Keychain AES-256-GCM',
                            )
                        : hasWrapped
                            ? context.l10n.settingsKeyWrapFallback
                            : context.l10n.settingsKeyWrapSoftware,
                    style: const TextStyle(fontSize: 12),
                  ),
                  trailing: const Icon(Icons.chevron_right),
                  onTap: _showDiagnosticsModal,
                ),
              );
            },
          ),
          const SizedBox(height: 8),
          Builder(
            builder: (context) {
              final engine = ref.read(engineServiceProvider);
              Map<String, String>? crypto;
              try {
                crypto = engine.parseCryptoBackendSummary(engine.getDiagnostics());
              } catch (_) {}
              final resolver = crypto?['resolver'] ?? 'RingResolver+DefaultFallback';
              final preferred = crypto?['preferred_cipher'] ?? 'AES-256-GCM / ChaCha20-Poly1305';
              final hwAes = crypto?['hardware_aes_gcm'] == 'true';
              return Card(
                child: ListTile(
                  leading: Icon(
                    hwAes ? Icons.bolt_rounded : Icons.lock_outline_rounded,
                    color: hwAes ? Colors.teal : Colors.blueGrey,
                  ),
                  title: Text(context.l10n.settingsCryptoBackendTitle),
                  subtitle: Text(
                    '$resolver · $preferred${hwAes ? " (HW AES-NI / ARMv8)" : ""}',
                    style: const TextStyle(fontSize: 12),
                  ),
                  trailing: const Icon(Icons.chevron_right),
                  onTap: _showDiagnosticsModal,
                ),
              );
            },
          ),
          if (Platform.isLinux) ...[
            const SizedBox(height: 12),
            Card(
              child: Padding(
                padding: const EdgeInsets.all(12),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        const Icon(Icons.shield_outlined, size: 18),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            context.l10n.settingsLinuxFirewallTitle,
                            style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    for (final hint in LinuxFirewallHint.allHints()) ...[
                      Row(
                        children: [
                          Expanded(
                            child: Text(
                              hint.toolName,
                              style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
                            ),
                          ),
                          IconButton(
                            icon: const Icon(Icons.copy, size: 16),
                            tooltip: context.l10n.settingsCopyCommand(hint.toolName),
                            visualDensity: VisualDensity.compact,
                            onPressed: () {
                              Clipboard.setData(ClipboardData(text: hint.command));
                              ScaffoldMessenger.of(context).showSnackBar(
                                SnackBar(
                                  content: Text(context.l10n.settingsCopiedCommand(hint.toolName)),
                                ),
                              );
                            },
                          ),
                        ],
                      ),
                      SelectableText(
                        hint.command,
                        style: const TextStyle(fontFamily: 'monospace', fontSize: 11),
                      ),
                      const SizedBox(height: 6),
                    ],
                  ],
                ),
              ),
            ),
          ],
          const SizedBox(height: 12),
          Wrap(
            spacing: 10,
            runSpacing: 8,
            children: [
              FilledButton.tonalIcon(
                icon: const Icon(Icons.analytics_outlined),
                label: Text(context.l10n.settingsExportDiagnostics),
                onPressed: _showDiagnosticsModal,
              ),
              OutlinedButton.icon(
                icon: const Icon(Icons.bug_report_outlined),
                label: Text(context.l10n.settingsReportIssue),
                onPressed: _reportIssueWithDiagnostics,
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// Opens Flutter's built-in Open-Source Licenses page for PeerBolt (#42 / I1).
void showAppLicensesPage(BuildContext context) {
  showLicensePage(
    context: context,
    applicationName: BrandConfig.appName,
    applicationVersion: BrandConfig.appVersion,
    applicationLegalese:
        '© 2026 Premansh Tripathi · Offline-first encrypted P2P file transfer',
  );
}

/// Shows a scannable QR dialog pointing to the public downloads page (#42 / F5).
Future<void> showShareAppLinkDialog(
  BuildContext context, {
  String? downloadsUrl,
}) {
  return showDialog<void>(
    context: context,
    builder: (_) => ShareAppLinkDialog(downloadsUrl: downloadsUrl),
  );
}

/// Scannable QR modal for inviting another device to install PeerBolt (#42 / F5).
class ShareAppLinkDialog extends StatelessWidget {
  final String? downloadsUrl;

  const ShareAppLinkDialog({super.key, this.downloadsUrl});

  @override
  Widget build(BuildContext context) {
    final url = downloadsUrl ?? BrandConfig.downloadsUrl;
    return AlertDialog(
      title: Text(context.l10n.shareAppDialogTitle(BrandConfig.appName)),
      content: SizedBox(
        width: 280,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                context.l10n.shareAppDialogBody(BrandConfig.appName),
                textAlign: TextAlign.center,
                style: const TextStyle(fontSize: 13),
              ),
              const SizedBox(height: 16),
              Container(
                width: 224,
                height: 224,
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: Colors.white,
                  borderRadius: BorderRadius.circular(12),
                ),
                child: QrImageView(
                  data: url,
                  version: QrVersions.auto,
                  size: 200,
                  backgroundColor: Colors.white,
                ),
              ),
              const SizedBox(height: 12),
              SelectableText(
                url,
                textAlign: TextAlign.center,
                style: const TextStyle(
                  fontFamily: 'monospace',
                  fontSize: 12,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton.icon(
          icon: const Icon(Icons.copy, size: 16),
          label: Text(context.l10n.actionCopyLink),
          onPressed: () {
            Clipboard.setData(ClipboardData(text: url));
            ScaffoldMessenger.of(context).showSnackBar(
              SnackBar(content: Text(context.l10n.shareAppCopiedLink)),
            );
          },
        ),
        TextButton.icon(
          icon: const Icon(Icons.open_in_new, size: 16),
          label: Text(context.l10n.actionOpen),
          onPressed: () {
            unawaited(PeerBoltPlatformChannel.openUrl(url));
            Navigator.of(context).pop();
          },
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(context.l10n.actionClose),
        ),
      ],
    );
  }
}
