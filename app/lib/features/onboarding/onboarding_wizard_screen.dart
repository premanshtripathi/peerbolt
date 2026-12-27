// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'dart:io';
import 'package:file_picker/file_picker.dart';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import '../../core/brand_config.dart';
import '../../l10n/l10n.dart';
import '../../core/linux_firewall_helper.dart';
import '../../core/windows_firewall_helper.dart';
import '../../core/engine_controller.dart';
import '../../native_channels/platform_channels.dart';

/// Snapshot of runtime permission/setup statuses shown in the onboarding wizard (#42b).
class OnboardingStatusSnapshot {
  final bool notificationsGranted;
  final bool storageGranted;
  final bool allFilesAccessBuildEnabled;
  final bool nearbyWifiGranted;
  final bool batteryUnrestricted;
  final String manufacturer;

  const OnboardingStatusSnapshot({
    this.notificationsGranted = false,
    this.storageGranted = false,
    this.allFilesAccessBuildEnabled = true,
    this.nearbyWifiGranted = false,
    this.batteryUnrestricted = false,
    this.manufacturer = '',
  });
}

/// Platform adapter injected into [OnboardingWizardScreen] so all OS branches
/// (Android, Linux, Windows, macOS) are cleanly unit/widget-testable without FFI.
class OnboardingPlatformAdapter {
  final bool isAndroid;
  final bool isLinux;
  final bool isWindows;
  final bool isMacOS;
  final bool isIOS;
  final Future<OnboardingStatusSnapshot> Function() loadStatus;
  final Future<bool> Function() requestNotifications;
  final Future<bool> Function() requestStorage;
  final Future<bool> Function() requestNearbyWifi;
  final Future<bool> Function() openBatterySettings;
  final Future<String?> Function() pickReceiveFolder;
  final Future<bool> Function() checkWindowsFirewall;

  const OnboardingPlatformAdapter({
    required this.isAndroid,
    required this.isLinux,
    required this.isWindows,
    required this.isMacOS,
    this.isIOS = false,
    required this.loadStatus,
    required this.requestNotifications,
    required this.requestStorage,
    required this.requestNearbyWifi,
    required this.openBatterySettings,
    required this.pickReceiveFolder,
    required this.checkWindowsFirewall,
  });

  factory OnboardingPlatformAdapter.live({
    Future<void> Function(String path, {String? bookmark})? onDesktopFolderPicked,
  }) {
    return OnboardingPlatformAdapter(
      isAndroid: Platform.isAndroid,
      isLinux: Platform.isLinux,
      isWindows: Platform.isWindows,
      isMacOS: Platform.isMacOS,
      isIOS: Platform.isIOS,
      loadStatus: () async {
        if (!Platform.isAndroid) {
          final notifGranted = (Platform.isMacOS || Platform.isIOS)
              ? await PeerBoltPlatformChannel.hasNotificationPermission()
              : true;
          return OnboardingStatusSnapshot(
            notificationsGranted: notifGranted,
            storageGranted: true,
            nearbyWifiGranted: true,
            batteryUnrestricted: true,
          );
        }
        final results = await Future.wait<Object>([
          PeerBoltPlatformChannel.hasNotificationPermission(),
          PeerBoltPlatformChannel.hasStoragePermission(),
          PeerBoltPlatformChannel.hasNearbyWifiPermission(),
          PeerBoltPlatformChannel.isIgnoringBatteryOptimizations(),
          PeerBoltPlatformChannel.getDeviceManufacturer(),
          PeerBoltPlatformChannel.isAllFilesAccessBuildEnabled(),
        ]);
        final allFilesBuild = results[5] as bool;
        final currentDir = await PeerBoltPlatformChannel.getPublicDownloadsDir() ?? '';
        final hasSafGrant = currentDir.trim().startsWith('content://');
        return OnboardingStatusSnapshot(
          notificationsGranted: results[0] as bool,
          storageGranted: allFilesBuild ? (results[1] as bool) : hasSafGrant,
          allFilesAccessBuildEnabled: allFilesBuild,
          nearbyWifiGranted: results[2] as bool,
          batteryUnrestricted: results[3] as bool,
          manufacturer: results[4] as String,
        );
      },
      requestNotifications: PeerBoltPlatformChannel.requestNotificationPermission,
      requestStorage: PeerBoltPlatformChannel.requestStoragePermission,
      requestNearbyWifi: PeerBoltPlatformChannel.requestNearbyWifiPermission,
      openBatterySettings: PeerBoltPlatformChannel.openBatteryOptimizationSettings,
      pickReceiveFolder: () async {
        if (Platform.isAndroid) {
          final picked = await PeerBoltPlatformChannel.pickDirectoryZeroCopy();
          if (picked != null && picked.isNotEmpty) {
            await onDesktopFolderPicked?.call(picked);
            return picked;
          }
          return null;
        }
        if (Platform.isMacOS) {
          final res = await PeerBoltPlatformChannel.pickDirectoryWithBookmark();
          final path = res?['path'];
          if (path != null && path.isNotEmpty) {
            await onDesktopFolderPicked?.call(path, bookmark: res?['bookmark']);
            return path;
          }
          return null;
        }
        final picked = await FilePicker.platform.getDirectoryPath(
          dialogTitle: 'Choose ${BrandConfig.appName} Receive Folder',
        );
        if (picked != null && picked.isNotEmpty) {
          await onDesktopFolderPicked?.call(picked);
          return picked;
        }
        return null;
      },
      checkWindowsFirewall: PeerBoltPlatformChannel.checkAndFixFirewallRules,
    );
  }
}

/// Tailored OEM background/battery advice for Android vendors that aggressively
/// throttle background transfer services (#42b / F4).
String oemBatteryGuidanceForManufacturer(String manufacturer) {
  final m = manufacturer.trim().toLowerCase();
  if (m.contains('xiaomi') || m.contains('redmi') || m.contains('poco')) {
    return 'Xiaomi / HyperOS / MIUI: Set Battery Saver to "No restrictions" so large multi-GB transfers are not killed when the screen locks.';
  }
  if (m.contains('samsung')) {
    return 'Samsung One UI: Set Battery to "Unrestricted" so background discovery and large receives stay active with the screen off.';
  }
  if (m.contains('oneplus') || m.contains('oppo') || m.contains('realme')) {
    return 'OnePlus / ColorOS / Realme UI: Allow background activity and disable battery optimization to prevent stalled screen-off transfers.';
  }
  if (m.contains('vivo') || m.contains('iqoo')) {
    return 'Vivo / FuntouchOS: Enable "High background power consumption" for ${BrandConfig.appName} if large receives pause in the background.';
  }
  if (m.contains('huawei') || m.contains('honor')) {
    return 'Huawei / Honor: Switch App Launch to "Manage manually" and keep Run in background enabled for uninterrupted transfers.';
  }
  return 'Optional: Setting Battery to "Unrestricted" prevents Android from pausing large multi-GB transfers when your screen turns off.';
}

/// Clean, skippable one-time first-launch setup wizard (#42b / F4).
///
/// Covers core up-front permissions (Notifications, Storage / Receive Folder,
/// Local Network / Nearby Wi-Fi, and optional OEM battery guidance) while keeping
/// Camera strictly just-in-time on first QR scan.
class OnboardingWizardScreen extends StatefulWidget {
  final String initialDeviceName;
  final String initialDownloadDir;
  final OnboardingPlatformAdapter adapter;
  final Future<void> Function({
    required String deviceName,
    required bool skipped,
  }) onComplete;
  final Future<String?> Function()? onRefreshAndroidDownloadDir;
  final String initialLocaleCode;
  final ValueChanged<String>? onLocaleChanged;

  const OnboardingWizardScreen({
    super.key,
    required this.initialDeviceName,
    required this.initialDownloadDir,
    required this.adapter,
    required this.onComplete,
    this.onRefreshAndroidDownloadDir,
    this.initialLocaleCode = 'system',
    this.onLocaleChanged,
  });

  @override
  State<OnboardingWizardScreen> createState() => _OnboardingWizardScreenState();
}

enum _WizardStepKind { welcome, notifications, storage, networkAndPower }

class _OnboardingWizardScreenState extends State<OnboardingWizardScreen>
    with WidgetsBindingObserver {
  late final TextEditingController _deviceNameCtrl;
  late String _downloadDir;
  late String _selectedLocale;
  late final List<_WizardStepKind> _steps;
  int _stepIndex = 0;
  bool _finishing = false;
  bool _firewallConfigured = false;
  bool _statusLoaded = false;
  bool _autoPromptInFlight = false;
  final Set<_WizardStepKind> _autoPromptedSteps = <_WizardStepKind>{};
  OnboardingStatusSnapshot _status = const OnboardingStatusSnapshot();

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _deviceNameCtrl = TextEditingController(text: widget.initialDeviceName);
    _downloadDir = widget.initialDownloadDir;
    _selectedLocale = widget.initialLocaleCode;
    final hasNotificationsStep =
        widget.adapter.isAndroid || widget.adapter.isMacOS || widget.adapter.isIOS;
    _steps = hasNotificationsStep
        ? const [
            _WizardStepKind.welcome,
            _WizardStepKind.storage,
            _WizardStepKind.notifications,
            _WizardStepKind.networkAndPower,
          ]
        : const [
            _WizardStepKind.welcome,
            _WizardStepKind.storage,
            _WizardStepKind.networkAndPower,
          ];
    unawaited(_refreshStatus());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _deviceNameCtrl.dispose();
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) {
      unawaited(_refreshStatus(alsoRefreshAndroidDir: true));
    }
  }

  Future<void> _refreshStatus({bool alsoRefreshAndroidDir = false}) async {
    final snap = await widget.adapter.loadStatus();
    String? refreshedDir;
    if (alsoRefreshAndroidDir &&
        widget.adapter.isAndroid &&
        snap.storageGranted &&
        widget.onRefreshAndroidDownloadDir != null) {
      refreshedDir = await widget.onRefreshAndroidDownloadDir!();
    }
    if (!mounted) return;
    setState(() {
      _status = snap;
      _statusLoaded = true;
      if (refreshedDir != null && refreshedDir.isNotEmpty) {
        _downloadDir = refreshedDir;
      }
    });
    _scheduleAutoPromptForCurrentStep();
  }

  bool _shouldAutoPromptStep(_WizardStepKind kind) {
    switch (kind) {
      case _WizardStepKind.notifications:
        return (widget.adapter.isAndroid ||
                widget.adapter.isMacOS ||
                widget.adapter.isIOS) &&
            !_status.notificationsGranted;
      case _WizardStepKind.networkAndPower:
        return widget.adapter.isAndroid && !_status.nearbyWifiGranted;
      case _WizardStepKind.welcome:
      case _WizardStepKind.storage:
        // Never auto-redirect to external Settings screens or OS file pickers.
        return false;
    }
  }

  void _scheduleAutoPromptForCurrentStep() {
    if (!mounted || !_statusLoaded || _finishing || _autoPromptInFlight) return;
    final kind = _steps[_stepIndex];
    if (_autoPromptedSteps.contains(kind)) return;
    if (!_shouldAutoPromptStep(kind)) return;
    _autoPromptedSteps.add(kind);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || _finishing || _steps[_stepIndex] != kind) return;
      unawaited(_runAutoPromptForStep(kind));
    });
  }

  Future<void> _runAutoPromptForStep(_WizardStepKind kind) async {
    if (!mounted || _autoPromptInFlight) return;
    _autoPromptInFlight = true;
    try {
      switch (kind) {
        case _WizardStepKind.notifications:
          await widget.adapter.requestNotifications();
          await _refreshStatus();
          break;
        case _WizardStepKind.networkAndPower:
          await widget.adapter.requestNearbyWifi();
          await _refreshStatus();
          break;
        case _WizardStepKind.welcome:
        case _WizardStepKind.storage:
          break;
      }
    } finally {
      _autoPromptInFlight = false;
    }
  }

  Future<void> _finish({required bool skipped}) async {
    if (_finishing) return;
    setState(() => _finishing = true);
    final name = _deviceNameCtrl.text.trim().isNotEmpty
        ? _deviceNameCtrl.text.trim()
        : widget.initialDeviceName;
    try {
      await widget.onComplete(deviceName: name, skipped: skipped);
    } finally {
      if (mounted) {
        setState(() => _finishing = false);
      }
    }
  }

  void _nextStep() {
    if (_stepIndex + 1 < _steps.length) {
      setState(() => _stepIndex += 1);
      _scheduleAutoPromptForCurrentStep();
    } else {
      unawaited(_finish(skipped: false));
    }
  }

  void _prevStep() {
    if (_stepIndex > 0) {
      setState(() => _stepIndex -= 1);
    }
  }

  Widget _statusChip({required bool granted, required String grantedLabel, required String pendingLabel}) {
    final color = granted ? Colors.green : Colors.orange;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.14),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: color.withValues(alpha: 0.5)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            granted ? Icons.check_circle : Icons.schedule,
            size: 14,
            color: color.shade700,
          ),
          const SizedBox(width: 5),
          Flexible(
            child: Text(
              granted ? grantedLabel : pendingLabel,
              style: TextStyle(
                fontSize: 12,
                fontWeight: FontWeight.w600,
                color: color.shade800,
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildStepHeader(
    BuildContext context, {
    required IconData icon,
    required String title,
    String? subtitle,
    Widget? trailingChip,
  }) {
    final theme = Theme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            Container(
              width: 44,
              height: 44,
              decoration: BoxDecoration(
                color: theme.colorScheme.primaryContainer,
                borderRadius: BorderRadius.circular(12),
              ),
              child: Icon(icon, size: 24, color: theme.colorScheme.onPrimaryContainer),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Wrap(
                spacing: 8,
                runSpacing: 6,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Text(
                    title,
                    style: theme.textTheme.headlineSmall?.copyWith(fontWeight: FontWeight.bold),
                  ),
                  if (trailingChip != null) trailingChip,
                ],
              ),
            ),
          ],
        ),
        if (subtitle != null && subtitle.isNotEmpty) ...[
          const SizedBox(height: 12),
          Text(
            subtitle,
            style: theme.textTheme.bodyMedium?.copyWith(
              color: theme.colorScheme.onSurfaceVariant,
              height: 1.4,
            ),
          ),
        ],
      ],
    );
  }

  Widget _buildStepContent(BuildContext context, _WizardStepKind kind) {
    final theme = Theme.of(context);
    final l10n = context.l10n;
    switch (kind) {
      case _WizardStepKind.welcome:
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Center(
              child: Container(
                width: 72,
                height: 72,
                decoration: BoxDecoration(
                  color: theme.colorScheme.primaryContainer,
                  borderRadius: BorderRadius.circular(20),
                ),
                child: Icon(
                  Icons.bolt_rounded,
                  size: 40,
                  color: theme.colorScheme.onPrimaryContainer,
                ),
              ),
            ),
            const SizedBox(height: 18),
            Text(
              l10n.onboardingWelcomeTitle(BrandConfig.appName),
              style: theme.textTheme.headlineSmall?.copyWith(fontWeight: FontWeight.bold),
            ),
            const SizedBox(height: 8),
            Text(
              l10n.onboardingWelcomeBody,
              style: const TextStyle(fontSize: 14),
            ),
            const SizedBox(height: 18),
            TextField(
              controller: _deviceNameCtrl,
              decoration: InputDecoration(
                labelText: l10n.onboardingDeviceNameLabel,
                helperText: l10n.onboardingDeviceNameHelper,
                prefixIcon: const Icon(Icons.devices_outlined),
                border: const OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 16),
            if (widget.onLocaleChanged != null) ...[
              Text(
                l10n.settingsLanguageTitle,
                style: theme.textTheme.labelLarge?.copyWith(fontWeight: FontWeight.w600),
              ),
              const SizedBox(height: 8),
              SizedBox(
                width: double.infinity,
                child: SegmentedButton<String>(
                  segments: [
                    ButtonSegment<String>(value: 'system', label: Text(l10n.settingsLanguageSystem)),
                    ButtonSegment<String>(value: 'en', label: Text(l10n.settingsLanguageEnglish)),
                    ButtonSegment<String>(value: 'hi', label: Text(l10n.settingsLanguageHindi)),
                  ],
                  selected: {_selectedLocale},
                  onSelectionChanged: (selection) {
                    final next = selection.first;
                    setState(() => _selectedLocale = next);
                    widget.onLocaleChanged?.call(next);
                  },
                ),
              ),
              const SizedBox(height: 16),
            ],
            Card(
              child: Padding(
                padding: const EdgeInsets.all(12),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Icon(Icons.camera_alt_outlined, size: 20, color: theme.colorScheme.primary),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(
                        l10n.onboardingCameraPrivacyNote,
                        style: const TextStyle(fontSize: 12.5),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ],
        );

      case _WizardStepKind.notifications:
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _buildStepHeader(
              context,
              icon: Icons.notifications_active_outlined,
              title: l10n.onboardingNotificationsTitle,
              subtitle: l10n.onboardingNotificationsBody,
              trailingChip: _statusChip(
                granted: _status.notificationsGranted,
                grantedLabel: l10n.onboardingStatusAllowed,
                pendingLabel: l10n.onboardingStatusNotAllowed,
              ),
            ),
            const SizedBox(height: 18),
            Card(
              child: Padding(
                padding: const EdgeInsets.all(14),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      l10n.onboardingNotificationsWhyTitle,
                      style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
                    ),
                    const SizedBox(height: 6),
                    Text(
                      l10n.onboardingNotificationsWhyBody,
                      style: const TextStyle(fontSize: 12.5),
                    ),
                    const SizedBox(height: 14),
                    FilledButton.icon(
                      icon: Icon(_status.notificationsGranted ? Icons.check : Icons.notifications_outlined),
                      label: Text(
                        _status.notificationsGranted
                            ? l10n.onboardingNotificationsEnabled
                            : l10n.onboardingNotificationsAllow,
                      ),
                      onPressed: _status.notificationsGranted
                          ? null
                          : () async {
                              _autoPromptedSteps.add(_WizardStepKind.notifications);
                              await widget.adapter.requestNotifications();
                              await _refreshStatus();
                            },
                    ),
                  ],
                ),
              ),
            ),
          ],
        );

      case _WizardStepKind.storage:
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _buildStepHeader(
              context,
              icon: Icons.folder_outlined,
              title: l10n.onboardingStorageTitle,
              subtitle: widget.adapter.isAndroid
                  ? l10n.onboardingStorageAndroidBody
                  : l10n.onboardingStorageDesktopBody,
              trailingChip: widget.adapter.isAndroid
                  ? _statusChip(
                      granted: _status.storageGranted,
                      grantedLabel: l10n.onboardingStatusPublicDownloads,
                      pendingLabel: l10n.onboardingStatusAppFallback,
                    )
                  : null,
            ),
            const SizedBox(height: 16),
            Card(
              child: Padding(
                padding: const EdgeInsets.all(14),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      l10n.onboardingCurrentReceiveFolder,
                      style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 12.5),
                    ),
                    const SizedBox(height: 6),
                    SelectableText(
                      _downloadDir.isNotEmpty
                          ? PeerBoltEngineService.formatDisplayDownloadDir(_downloadDir)
                          : 'Downloads/PeerBolt',
                      style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
                    ),
                    const SizedBox(height: 14),
                    if (widget.adapter.isAndroid && _status.allFilesAccessBuildEnabled)
                      FilledButton.icon(
                        icon: Icon(_status.storageGranted ? Icons.check : Icons.folder_open),
                        label: Text(
                          _status.storageGranted
                              ? l10n.onboardingStorageReady
                              : l10n.onboardingStorageAllow,
                        ),
                        onPressed: _status.storageGranted
                            ? null
                            : () async {
                                await widget.adapter.requestStorage();
                                await _refreshStatus(alsoRefreshAndroidDir: true);
                              },
                      )
                    else if (widget.adapter.isAndroid)
                      FilledButton.icon(
                        icon: Icon(
                          _downloadDir.trim().startsWith('content://')
                              ? Icons.check_circle_outline
                              : Icons.folder_open,
                        ),
                        label: Text(
                          _downloadDir.trim().startsWith('content://')
                              ? 'Change Receive Folder'
                              : 'Choose & Grant Receive Folder',
                        ),
                        onPressed: () async {
                          final picked = await widget.adapter.pickReceiveFolder();
                          if (picked != null && picked.isNotEmpty && mounted) {
                            setState(() {
                              _downloadDir = picked;
                              _status = OnboardingStatusSnapshot(
                                notificationsGranted: _status.notificationsGranted,
                                storageGranted: picked.trim().startsWith('content://'),
                                allFilesAccessBuildEnabled: _status.allFilesAccessBuildEnabled,
                                nearbyWifiGranted: _status.nearbyWifiGranted,
                                batteryUnrestricted: _status.batteryUnrestricted,
                                manufacturer: _status.manufacturer,
                              );
                            });
                          }
                        },
                      )
                    else
                      OutlinedButton.icon(
                        icon: const Icon(Icons.folder_open),
                        label: Text(l10n.onboardingChooseFolder),
                        onPressed: () async {
                          final picked = await widget.adapter.pickReceiveFolder();
                          if (picked != null && picked.isNotEmpty && mounted) {
                            setState(() => _downloadDir = picked);
                          }
                        },
                      ),
                  ],
                ),
              ),
            ),
          ],
        );

      case _WizardStepKind.networkAndPower:
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _buildStepHeader(
              context,
              icon: Icons.wifi_tethering_rounded,
              title: widget.adapter.isAndroid
                  ? l10n.onboardingNetworkAndroidTitle
                  : l10n.onboardingNetworkDesktopTitle,
            ),
            const SizedBox(height: 12),
            if (widget.adapter.isAndroid) ...[
              Card(
                child: Padding(
                  padding: const EdgeInsets.all(14),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Wrap(
                        spacing: 8,
                        runSpacing: 6,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Text(
                            l10n.onboardingNearbyWifiTitle,
                            style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13.5),
                          ),
                          _statusChip(
                            granted: _status.nearbyWifiGranted,
                            grantedLabel: l10n.onboardingStatusAllowed,
                            pendingLabel: l10n.onboardingStatusRecommended,
                          ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      Text(
                        l10n.onboardingNearbyWifiBody,
                        style: const TextStyle(fontSize: 12.5),
                      ),
                      const SizedBox(height: 10),
                      FilledButton.tonalIcon(
                        icon: Icon(_status.nearbyWifiGranted ? Icons.check : Icons.wifi_find),
                        label: Text(
                          _status.nearbyWifiGranted
                              ? l10n.onboardingNearbyWifiEnabled
                              : l10n.onboardingNearbyWifiAllow,
                        ),
                        onPressed: _status.nearbyWifiGranted
                            ? null
                            : () async {
                                _autoPromptedSteps.add(_WizardStepKind.networkAndPower);
                                await widget.adapter.requestNearbyWifi();
                                await _refreshStatus();
                              },
                      ),
                    ],
                  ),
                ),
              ),
              const SizedBox(height: 10),
              Card(
                child: Padding(
                  padding: const EdgeInsets.all(14),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Wrap(
                        spacing: 8,
                        runSpacing: 6,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Text(
                            l10n.onboardingBatteryTitle,
                            style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13.5),
                          ),
                          _statusChip(
                            granted: _status.batteryUnrestricted,
                            grantedLabel: l10n.onboardingStatusUnrestricted,
                            pendingLabel: l10n.onboardingStatusStandard,
                          ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      Text(
                        oemBatteryGuidanceForManufacturer(_status.manufacturer),
                        style: const TextStyle(fontSize: 12.5),
                      ),
                      const SizedBox(height: 10),
                      OutlinedButton.icon(
                        icon: const Icon(Icons.battery_saver_outlined),
                        label: Text(l10n.onboardingOpenBatterySettings),
                        onPressed: () async {
                          await widget.adapter.openBatterySettings();
                        },
                      ),
                    ],
                  ),
                ),
              ),
            ] else ...[
              Card(
                child: Padding(
                  padding: const EdgeInsets.all(14),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        l10n.onboardingLanFirewallTitle,
                        style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13.5),
                      ),
                      const SizedBox(height: 6),
                      Text(
                        l10n.onboardingLanFirewallSummary(BrandConfig.appName),
                        style: const TextStyle(fontSize: 12.5),
                      ),
                      const SizedBox(height: 12),
                      if (widget.adapter.isWindows) ...[
                        FilledButton.tonalIcon(
                          icon: Icon(_firewallConfigured ? Icons.check : Icons.shield_outlined),
                          label: Text(
                            _firewallConfigured
                                ? l10n.onboardingWindowsFirewallChecked
                                : l10n.onboardingAllowWindowsFirewall,
                          ),
                          onPressed: () async {
                            final ok = await widget.adapter.checkWindowsFirewall();
                            if (mounted) {
                              setState(() => _firewallConfigured = ok);
                            }
                          },
                        ),
                        const SizedBox(height: 6),
                        const Text(
                          'Rules: ${WindowsFirewallHelper.tcpRuleName} & ${WindowsFirewallHelper.udpDiscoveryRuleName}',
                          style: TextStyle(fontSize: 11.5, color: Colors.grey),
                        ),
                      ] else if (widget.adapter.isLinux) ...[
                        Text(
                          l10n.onboardingLinuxFirewallIntro,
                          style: const TextStyle(fontSize: 12),
                        ),
                        const SizedBox(height: 6),
                        for (final hint in LinuxFirewallHint.allHints()) ...[
                          Row(
                            children: [
                              Expanded(
                                child: Text(
                                  hint.toolName,
                                  style: const TextStyle(fontSize: 11.5, fontWeight: FontWeight.w600),
                                ),
                              ),
                              IconButton(
                                icon: const Icon(Icons.copy, size: 15),
                                tooltip: hint.toolName,
                                visualDensity: VisualDensity.compact,
                                onPressed: () {
                                  Clipboard.setData(ClipboardData(text: hint.command));
                                  ScaffoldMessenger.of(context).showSnackBar(
                                    SnackBar(content: Text(l10n.copiedToolCommand(hint.toolName))),
                                  );
                                },
                              ),
                            ],
                          ),
                          SelectableText(
                            hint.command,
                            style: const TextStyle(fontFamily: 'monospace', fontSize: 11),
                          ),
                          const SizedBox(height: 4),
                        ],
                      ] else ...[
                        Text(
                          l10n.onboardingMacosLocalNetworkTip,
                          style: const TextStyle(fontSize: 12.5),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            ],
          ],
        );
    }
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final isLastStep = _stepIndex == _steps.length - 1;
    final progress = (_stepIndex + 1) / _steps.length;
    final needsMandatorySaf = widget.adapter.isAndroid &&
        !_status.allFilesAccessBuildEnabled &&
        !_downloadDir.trim().startsWith('content://');
    final blockNextOnStorage =
        _steps[_stepIndex] == _WizardStepKind.storage && needsMandatorySaf;

    return Scaffold(
      appBar: AppBar(
        automaticallyImplyLeading: false,
        title: Text(l10n.quickSetupTitle(_stepIndex + 1, _steps.length)),
        actions: [
          TextButton(
            onPressed: (_finishing || needsMandatorySaf) ? null : () => _finish(skipped: true),
            child: Text(l10n.actionSkipForNow),
          ),
        ],
        bottom: PreferredSize(
          preferredSize: const Size.fromHeight(4),
          child: LinearProgressIndicator(value: progress),
        ),
      ),
      body: SafeArea(
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 560),
            child: Column(
              children: [
                Expanded(
                  child: SingleChildScrollView(
                    padding: const EdgeInsets.fromLTRB(20, 20, 20, 12),
                    child: _buildStepContent(context, _steps[_stepIndex]),
                  ),
                ),
                Padding(
                  padding: const EdgeInsets.fromLTRB(20, 8, 20, 20),
                  child: SizedBox(
                    width: double.infinity,
                    child: Wrap(
                      alignment: _stepIndex > 0
                          ? WrapAlignment.spaceBetween
                          : WrapAlignment.end,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      spacing: 8,
                      runSpacing: 8,
                      children: [
                        if (_stepIndex > 0)
                          OutlinedButton(
                            onPressed: _finishing ? null : _prevStep,
                            child: Text(l10n.actionBack),
                          ),
                        FilledButton.icon(
                          icon: Icon(isLastStep ? Icons.send_rounded : Icons.arrow_forward),
                          label: Text(isLastStep ? l10n.actionStartSending : l10n.actionNext),
                          onPressed: (_finishing || blockNextOnStorage) ? null : _nextStep,
                        ),
                      ],
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
