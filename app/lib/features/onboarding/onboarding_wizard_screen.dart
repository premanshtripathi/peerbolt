import 'dart:async';
import 'dart:io';
import 'package:file_picker/file_picker.dart';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import '../../core/brand_config.dart';
import '../../core/linux_firewall_helper.dart';
import '../../core/windows_firewall_helper.dart';
import '../../native_channels/platform_channels.dart';

/// Snapshot of runtime permission/setup statuses shown in the onboarding wizard (#42b).
class OnboardingStatusSnapshot {
  final bool notificationsGranted;
  final bool storageGranted;
  final bool nearbyWifiGranted;
  final bool batteryUnrestricted;
  final String manufacturer;

  const OnboardingStatusSnapshot({
    this.notificationsGranted = false,
    this.storageGranted = false,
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
      loadStatus: () async {
        if (!Platform.isAndroid) {
          return const OnboardingStatusSnapshot(
            notificationsGranted: true,
            storageGranted: true,
            nearbyWifiGranted: true,
            batteryUnrestricted: true,
          );
        }
        final results = await Future.wait<Object>([
          SecureSharePlatformChannel.hasNotificationPermission(),
          SecureSharePlatformChannel.hasStoragePermission(),
          SecureSharePlatformChannel.hasNearbyWifiPermission(),
          SecureSharePlatformChannel.isIgnoringBatteryOptimizations(),
          SecureSharePlatformChannel.getDeviceManufacturer(),
        ]);
        return OnboardingStatusSnapshot(
          notificationsGranted: results[0] as bool,
          storageGranted: results[1] as bool,
          nearbyWifiGranted: results[2] as bool,
          batteryUnrestricted: results[3] as bool,
          manufacturer: results[4] as String,
        );
      },
      requestNotifications: SecureSharePlatformChannel.requestNotificationPermission,
      requestStorage: SecureSharePlatformChannel.requestStoragePermission,
      requestNearbyWifi: SecureSharePlatformChannel.requestNearbyWifiPermission,
      openBatterySettings: SecureSharePlatformChannel.openBatteryOptimizationSettings,
      pickReceiveFolder: () async {
        if (Platform.isMacOS) {
          final res = await SecureSharePlatformChannel.pickDirectoryWithBookmark();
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
      checkWindowsFirewall: SecureSharePlatformChannel.checkAndFixFirewallRules,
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

  const OnboardingWizardScreen({
    super.key,
    required this.initialDeviceName,
    required this.initialDownloadDir,
    required this.adapter,
    required this.onComplete,
    this.onRefreshAndroidDownloadDir,
  });

  @override
  State<OnboardingWizardScreen> createState() => _OnboardingWizardScreenState();
}

enum _WizardStepKind { welcome, notifications, storage, networkAndPower }

class _OnboardingWizardScreenState extends State<OnboardingWizardScreen>
    with WidgetsBindingObserver {
  late final TextEditingController _deviceNameCtrl;
  late String _downloadDir;
  late final List<_WizardStepKind> _steps;
  int _stepIndex = 0;
  bool _finishing = false;
  bool _firewallConfigured = false;
  OnboardingStatusSnapshot _status = const OnboardingStatusSnapshot();

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _deviceNameCtrl = TextEditingController(text: widget.initialDeviceName);
    _downloadDir = widget.initialDownloadDir;
    _steps = widget.adapter.isAndroid
        ? const [
            _WizardStepKind.welcome,
            _WizardStepKind.notifications,
            _WizardStepKind.storage,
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
      if (refreshedDir != null && refreshedDir.isNotEmpty) {
        _downloadDir = refreshedDir;
      }
    });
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
          Text(
            granted ? grantedLabel : pendingLabel,
            style: TextStyle(
              fontSize: 12,
              fontWeight: FontWeight.w600,
              color: color.shade800,
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildStepContent(BuildContext context, _WizardStepKind kind) {
    final theme = Theme.of(context);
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
              'Welcome to ${BrandConfig.appName}',
              style: theme.textTheme.headlineSmall?.copyWith(fontWeight: FontWeight.bold),
            ),
            const SizedBox(height: 8),
            const Text(
              'Fast, end-to-end encrypted local file sharing directly between your devices — no cloud, no accounts, no cables required.',
              style: TextStyle(fontSize: 14),
            ),
            const SizedBox(height: 18),
            TextField(
              controller: _deviceNameCtrl,
              decoration: const InputDecoration(
                labelText: "This Device's Name",
                helperText: 'Shown to nearby devices on your local network',
                prefixIcon: Icon(Icons.devices_outlined),
                border: OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 16),
            Card(
              child: Padding(
                padding: const EdgeInsets.all(12),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Icon(Icons.camera_alt_outlined, size: 20, color: theme.colorScheme.primary),
                    const SizedBox(width: 10),
                    const Expanded(
                      child: Text(
                        'Privacy first: Camera access is never requested up front — only when you tap Scan QR.',
                        style: TextStyle(fontSize: 12.5),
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
            Row(
              children: [
                Icon(Icons.notifications_active_outlined, size: 32, color: theme.colorScheme.primary),
                const SizedBox(width: 12),
                Expanded(
                  child: Text(
                    'Notifications',
                    style: theme.textTheme.headlineSmall?.copyWith(fontWeight: FontWeight.bold),
                  ),
                ),
                _statusChip(
                  granted: _status.notificationsGranted,
                  grantedLabel: 'Allowed',
                  pendingLabel: 'Not allowed',
                ),
              ],
            ),
            const SizedBox(height: 12),
            const Text(
              'Allow notifications so you see incoming transfer requests, pairing verification codes, and live background transfer progress.',
              style: TextStyle(fontSize: 14),
            ),
            const SizedBox(height: 18),
            Card(
              child: Padding(
                padding: const EdgeInsets.all(14),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Text(
                      'Why Android needs this',
                      style: TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
                    ),
                    const SizedBox(height: 6),
                    const Text(
                      '• Accept or decline incoming transfers right from your notification shade.\n'
                      '• Keeps large foreground transfers alive when switching apps or locking your screen.',
                      style: TextStyle(fontSize: 12.5),
                    ),
                    const SizedBox(height: 14),
                    FilledButton.icon(
                      icon: Icon(_status.notificationsGranted ? Icons.check : Icons.notifications_outlined),
                      label: Text(_status.notificationsGranted ? 'Notifications Enabled' : 'Allow Notifications'),
                      onPressed: _status.notificationsGranted
                          ? null
                          : () async {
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
            Row(
              children: [
                Icon(Icons.folder_outlined, size: 32, color: theme.colorScheme.primary),
                const SizedBox(width: 12),
                Expanded(
                  child: Text(
                    'Storage & Receive Folder',
                    style: theme.textTheme.headlineSmall?.copyWith(fontWeight: FontWeight.bold),
                  ),
                ),
                if (widget.adapter.isAndroid)
                  _statusChip(
                    granted: _status.storageGranted,
                    grantedLabel: 'Public Downloads',
                    pendingLabel: 'App Fallback',
                  ),
              ],
            ),
            const SizedBox(height: 12),
            Text(
              widget.adapter.isAndroid
                  ? 'Grant storage access so received files save directly to Downloads/StraightSend and appear immediately in Files & Gallery. If you skip this, files still save safely in app storage.'
                  : 'Incoming files are saved to the folder below. Keep the default or choose another folder now.',
              style: const TextStyle(fontSize: 14),
            ),
            const SizedBox(height: 16),
            Card(
              child: Padding(
                padding: const EdgeInsets.all(14),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Text(
                      'Current Receive Folder',
                      style: TextStyle(fontWeight: FontWeight.bold, fontSize: 12.5),
                    ),
                    const SizedBox(height: 6),
                    SelectableText(
                      _downloadDir.isNotEmpty ? _downloadDir : 'Downloads/StraightSend',
                      style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
                    ),
                    const SizedBox(height: 14),
                    if (widget.adapter.isAndroid)
                      FilledButton.icon(
                        icon: Icon(_status.storageGranted ? Icons.check : Icons.folder_open),
                        label: Text(
                          _status.storageGranted
                              ? 'Public Downloads Ready'
                              : 'Allow Public Downloads Access',
                        ),
                        onPressed: _status.storageGranted
                            ? null
                            : () async {
                                await widget.adapter.requestStorage();
                                await _refreshStatus(alsoRefreshAndroidDir: true);
                              },
                      )
                    else
                      OutlinedButton.icon(
                        icon: const Icon(Icons.folder_open),
                        label: const Text('Choose Folder…'),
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
            Row(
              children: [
                Icon(Icons.wifi_tethering_rounded, size: 32, color: theme.colorScheme.primary),
                const SizedBox(width: 12),
                Expanded(
                  child: Text(
                    widget.adapter.isAndroid ? 'Local Network & Battery' : 'Local Network Ready',
                    style: theme.textTheme.headlineSmall?.copyWith(fontWeight: FontWeight.bold),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 12),
            if (widget.adapter.isAndroid) ...[
              Card(
                child: Padding(
                  padding: const EdgeInsets.all(14),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        children: [
                          const Expanded(
                            child: Text(
                              'Nearby Wi-Fi & Local Discovery',
                              style: TextStyle(fontWeight: FontWeight.bold, fontSize: 13.5),
                            ),
                          ),
                          _statusChip(
                            granted: _status.nearbyWifiGranted,
                            grantedLabel: 'Allowed',
                            pendingLabel: 'Recommended',
                          ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      const Text(
                        'Used strictly for discovering nearby devices, reading Wi-Fi band speed, and creating offline Direct QR hotspots — never for GPS tracking.',
                        style: TextStyle(fontSize: 12.5),
                      ),
                      const SizedBox(height: 10),
                      FilledButton.tonalIcon(
                        icon: Icon(_status.nearbyWifiGranted ? Icons.check : Icons.wifi_find),
                        label: Text(
                          _status.nearbyWifiGranted ? 'Nearby Wi-Fi Enabled' : 'Allow Nearby Wi-Fi',
                        ),
                        onPressed: _status.nearbyWifiGranted
                            ? null
                            : () async {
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
                      Row(
                        children: [
                          const Expanded(
                            child: Text(
                              'Background & Battery (Optional)',
                              style: TextStyle(fontWeight: FontWeight.bold, fontSize: 13.5),
                            ),
                          ),
                          _statusChip(
                            granted: _status.batteryUnrestricted,
                            grantedLabel: 'Unrestricted',
                            pendingLabel: 'Standard',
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
                        label: const Text('Open Battery Settings'),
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
                      const Text(
                        'LAN Discovery & Firewall Ports',
                        style: TextStyle(fontWeight: FontWeight.bold, fontSize: 13.5),
                      ),
                      const SizedBox(height: 6),
                      const Text(
                        '${BrandConfig.appName} discovers peers automatically over mDNS (UDP 5353) and LAN beacons (UDP 41318), and transfers over TCP 41330–41349.',
                        style: TextStyle(fontSize: 12.5),
                      ),
                      const SizedBox(height: 12),
                      if (widget.adapter.isWindows) ...[
                        FilledButton.tonalIcon(
                          icon: Icon(_firewallConfigured ? Icons.check : Icons.shield_outlined),
                          label: Text(
                            _firewallConfigured
                                ? 'Windows Firewall Checked'
                                : 'Allow Windows Firewall Rules',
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
                        const Text(
                          'If your distro runs UFW or firewalld, copy the rule below so peers can connect:',
                          style: TextStyle(fontSize: 12),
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
                                tooltip: 'Copy ${hint.toolName} command',
                                visualDensity: VisualDensity.compact,
                                onPressed: () {
                                  Clipboard.setData(ClipboardData(text: hint.command));
                                  ScaffoldMessenger.of(context).showSnackBar(
                                    SnackBar(content: Text('Copied ${hint.toolName} command')),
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
                        const Text(
                          'When macOS prompts for Local Network access on first discovery, click Allow so nearby phones and computers appear automatically.',
                          style: TextStyle(fontSize: 12.5),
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
    final isLastStep = _stepIndex == _steps.length - 1;
    final progress = (_stepIndex + 1) / _steps.length;

    return Scaffold(
      appBar: AppBar(
        automaticallyImplyLeading: false,
        title: Text('Quick Setup (${_stepIndex + 1}/${_steps.length})'),
        actions: [
          TextButton(
            onPressed: _finishing ? null : () => _finish(skipped: true),
            child: const Text('Skip for now'),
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
                  child: Row(
                    children: [
                      if (_stepIndex > 0)
                        OutlinedButton(
                          onPressed: _finishing ? null : _prevStep,
                          child: const Text('Back'),
                        )
                      else
                        const SizedBox.shrink(),
                      const Spacer(),
                      FilledButton.icon(
                        icon: Icon(isLastStep ? Icons.send_rounded : Icons.arrow_forward),
                        label: Text(isLastStep ? 'Start Sending' : 'Next'),
                        onPressed: _finishing ? null : _nextStep,
                      ),
                    ],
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
