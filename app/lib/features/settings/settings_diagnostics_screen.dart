import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'package:file_picker/file_picker.dart';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../bridge_generated/models.dart';
import '../../core/brand_config.dart';
import '../../core/diagnostics_export.dart';
import '../../core/engine_controller.dart';
import '../../core/linux_firewall_helper.dart';
import '../../core/windows_firewall_helper.dart';
import '../../native_channels/platform_channels.dart';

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

  Future<void> _refreshStoragePerm() async {
    final granted = await SecureSharePlatformChannel.hasStoragePermission();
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
      setState(() => _hasStoragePerm = granted);
    }
  }

  Future<void> _editDeviceName(String currentName) async {
    final controller = TextEditingController(text: currentName);
    final newName = await showDialog<String>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Rename This Device'),
        content: TextField(
          controller: controller,
          autofocus: true,
          maxLength: 48,
          decoration: const InputDecoration(
            labelText: 'Device Name',
            hintText: 'e.g. Premansh Laptop or Galaxy M12',
            border: OutlineInputBorder(),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(ctx, controller.text.trim()),
            child: const Text('Save'),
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
    if (Platform.isAndroid) {
      final hasPerm = await SecureSharePlatformChannel.hasStoragePermission();
      if (!hasPerm) {
        await SecureSharePlatformChannel.requestStoragePermission();
        await _refreshStoragePerm();
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              content: Text(
                'Enable "All files access" first, then pick your receive folder again.',
              ),
            ),
          );
        }
        return;
      }
    }

    String? picked;
    String? bookmark;
    if (Platform.isAndroid) {
      picked = await SecureSharePlatformChannel.pickDirectoryZeroCopy();
    } else if (Platform.isMacOS) {
      final res = await SecureSharePlatformChannel.pickDirectoryWithBookmark();
      picked = res?['path'];
      bookmark = res?['bookmark'];
    } else {
      picked = await FilePicker.platform.getDirectoryPath();
    }
    if (picked == null || picked.isEmpty) {
      if (mounted && Platform.isAndroid) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text(
              'No folder selected (or provider unsupported). Pick a folder inside Internal Storage or Downloads.',
            ),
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
          content: Text('Could not use folder: $e'),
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
        title: const Text('${BrandConfig.appName} Privacy Policy'),
        content: const SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                '1. Offline-First & End-to-End Encrypted',
                style: TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
              ),
              SizedBox(height: 4),
              Text(
                'Transfers happen directly over your local network using Noise XX/NNpsk0 encryption. No server ever sees your files, folders, clipboard items, or device keys.',
                style: TextStyle(fontSize: 12.5),
              ),
              SizedBox(height: 12),
              Text(
                '2. On-Device Data Only',
                style: TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
              ),
              SizedBox(height: 4),
              Text(
                'Settings, trusted peer fingerprints, transfer history, and the 5 MB rolling sanitized log stay strictly on your device. Ephemeral clipboard drops auto-expire after 15 minutes.',
                style: TextStyle(fontSize: 12.5),
              ),
              SizedBox(height: 12),
              Text(
                '3. Optional Zero-PII Anonymous Stats (Default OFF)',
                style: TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
              ),
              SizedBox(height: 4),
              Text(
                'If you explicitly opt in, only coarse metrics (app version, OS, transport class, wire error code, size/speed bucket) are sent over HTTPS with IP headers stripped at the edge. No data is shared with third parties, and you can withdraw consent at any time in Settings.',
                style: TextStyle(fontSize: 12.5),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () {
              unawaited(SecureSharePlatformChannel.openUrl(BrandConfig.privacyPolicyUrl));
              Navigator.of(ctx).pop();
            },
            child: const Text('Open Web Policy'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: const Text('Close'),
          ),
        ],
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
                  const Expanded(
                    child: Text(
                      'Sanitized Diagnostics Export',
                      style: TextStyle(fontWeight: FontWeight.bold, fontSize: 16),
                    ),
                  ),
                  IconButton(
                    icon: const Icon(Icons.save_alt_rounded),
                    tooltip: 'Save JSON file',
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
                                'Saved ${savedPath.split(Platform.pathSeparator).last}',
                              ),
                            ),
                          );
                        }
                      } catch (e) {
                        if (mounted) {
                          ScaffoldMessenger.of(context).showSnackBar(
                            SnackBar(
                              content: Text('Could not save diagnostics: $e'),
                              backgroundColor: Colors.red,
                            ),
                          );
                        }
                      }
                    },
                  ),
                  IconButton(
                    icon: const Icon(Icons.copy),
                    tooltip: 'Copy to clipboard',
                    onPressed: () {
                      Clipboard.setData(ClipboardData(text: formattedJson));
                      ScaffoldMessenger.of(context).showSnackBar(
                        const SnackBar(
                          content: Text('Diagnostics copied to clipboard'),
                        ),
                      );
                    },
                  ),
                ],
              ),
              const Text(
                'Includes OS/app version, crypto backend, interface summary, firewall status, and up to 200 sanitized wire error codes. Usernames, file paths, and IP addresses are stripped.',
                style: TextStyle(fontSize: 12, color: Colors.grey),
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

    return Scaffold(
      appBar: AppBar(
        title: const Text('Settings & Diagnostics'),
      ),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          // Device Identity & Receive Storage
          Text(
            'Device & Storage',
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
                  title: const Text('Device Name'),
                  subtitle: Text(
                    settings.deviceName.isNotEmpty
                        ? settings.deviceName
                        : 'Loading...',
                  ),
                  trailing: TextButton.icon(
                    icon: const Icon(Icons.edit, size: 18),
                    label: const Text('Rename'),
                    onPressed: () => _editDeviceName(settings.deviceName),
                  ),
                ),
                const Divider(height: 1),
                ListTile(
                  leading: const Icon(Icons.folder_special_outlined),
                  title: const Text('Receive Folder'),
                  subtitle: Text(
                    settings.downloadDir.isNotEmpty
                        ? settings.downloadDir
                        : 'Loading...',
                    style: const TextStyle(fontSize: 12),
                  ),
                  trailing: FilledButton.tonal(
                    onPressed: _pickReceiveFolder,
                    child: const Text('Change'),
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
                        child: const Text('Reset to Default Downloads/SecureShare'),
                      ),
                    ),
                  ),
                if (Platform.isAndroid) ...[
                  const Divider(height: 1),
                  ListTile(
                    leading: Icon(
                      _hasStoragePerm == true
                          ? Icons.verified_user_outlined
                          : Icons.warning_amber_rounded,
                      color:
                          _hasStoragePerm == true ? Colors.green : Colors.orange,
                    ),
                    title: const Text('All Files Access (Zero-Copy)'),
                    subtitle: Text(
                      _hasStoragePerm == true
                          ? 'Granted — direct public Downloads & fast large-file sending'
                          : 'Required for public folder receiving and zero-copy sending',
                      style: const TextStyle(fontSize: 12),
                    ),
                    trailing: _hasStoragePerm == true
                        ? const Icon(Icons.check, color: Colors.green)
                        : TextButton(
                            onPressed: () async {
                              await SecureSharePlatformChannel
                                  .requestStoragePermission();
                              await _refreshStoragePerm();
                            },
                            child: const Text('Grant'),
                          ),
                  ),
                ],
              ],
            ),
          ),

          const Divider(height: 32),

          // File Conflict Policy
          Text(
            'File Conflict Policy',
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
            child: const Column(
              children: [
                RadioListTile<FfiCollisionPolicy>(
                  title: Text('Auto-rename (recommended)'),
                  subtitle: Text(
                    'Saves duplicates as "file (1).ext" and merges folders safely',
                  ),
                  value: FfiCollisionPolicy.autoRename,
                ),
                RadioListTile<FfiCollisionPolicy>(
                  title: Text('Skip existing files'),
                  subtitle: Text(
                    'Keeps existing files untouched and skips transferring duplicates',
                  ),
                  value: FfiCollisionPolicy.skip,
                ),
                RadioListTile<FfiCollisionPolicy>(
                  title: Text('Overwrite existing files'),
                  subtitle: Text(
                    'Atomically replaces existing files with the incoming version',
                  ),
                  value: FfiCollisionPolicy.overwrite,
                ),
              ],
            ),
          ),

          const Divider(height: 32),

          // Link Preferences
          Text(
            'Link Preferences (§4.4, §9.5)',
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
            child: const Column(
              children: [
                RadioListTile<String>(
                  title: Text('Use all available links (Aggressive LAN)'),
                  subtitle: Text(
                    'Races Thunderbolt, 2.5G/1G Ethernet, and Wi-Fi simultaneously',
                  ),
                  value: 'all',
                ),
                RadioListTile<String>(
                  title: Text('Prefer wired links'),
                  subtitle: Text('Prioritizes Thunderbolt and Ethernet over Wi-Fi'),
                  value: 'prefer_wired',
                ),
                RadioListTile<String>(
                  title: Text('Wired only'),
                  subtitle: Text('Disables transfers over wireless adapters'),
                  value: 'wired_only',
                ),
              ],
            ),
          ),

          const Divider(height: 32),

          // Privacy & Logging
          Text(
            'Privacy & Logging (§9.5)',
            style: Theme.of(context)
                .textTheme
                .titleMedium
                ?.copyWith(fontWeight: FontWeight.bold),
          ),
          if (Platform.isLinux || Platform.isWindows || Platform.isMacOS)
            SwitchListTile(
              title: const Text('Keep Running in System Tray'),
              subtitle: const Text(
                'Closing the window hides SecureShare to the system tray so nearby devices can keep sending files.',
              ),
              value: settings.minimizeToTray,
              onChanged: (val) => ref
                  .read(appSettingsProvider.notifier)
                  .update(minimizeToTray: val),
            ),
          if (Platform.isAndroid)
            SwitchListTile(
              title: const Text('Keep Screen Dimmed During Transfers'),
              subtitle: const Text(
                'Dims screen brightness while awake to save battery and reduce heat on multi-GB transfers.',
              ),
              value: settings.dimScreenWhileTransferring,
              onChanged: (val) => ref
                  .read(appSettingsProvider.notifier)
                  .update(dimScreenWhileTransferring: val),
            ),
          SwitchListTile(
            title: const Text('Unredacted Debug Logging'),
            subtitle: const Text(
              'Includes exact file paths and IP addresses in secureshare.log (5 MB rolling cap). Keep disabled for privacy.',
            ),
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
                title: const Text('Anonymous Usage Stats (Optional)'),
                subtitle: Text(
                  compiledOut
                      ? 'Disabled at compile time (DISABLE_TELEMETRY).'
                      : 'Default OFF. Sends only coarse version, OS, transport, error code, and size/speed buckets — zero filenames, IPs, or device IDs.',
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
          Card(
            child: ListTile(
              leading: const Icon(Icons.privacy_tip_outlined, color: Colors.indigo),
              title: const Text('Privacy Policy'),
              subtitle: const Text(
                'Offline-first P2P · Zero third-party sharing · ${BrandConfig.siteDomain}/privacy',
                style: TextStyle(fontSize: 12),
              ),
              trailing: const Icon(Icons.chevron_right),
              onTap: _showPrivacyPolicyDialog,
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
                  title: const Text('Identity Key Protection'),
                  subtitle: Text(
                    hwActive
                        ? 'Hardware KeyWrap active (${Platform.isAndroid ? "Android Keystore AES-256-GCM" : "OS Keychain/DPAPI"})'
                        : hasWrapped
                            ? 'Wrapped key file present (software fallback)'
                            : 'Software key storage (no OS hardware keystore on this platform)',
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
                  title: const Text('Transport Crypto Backend'),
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
                    const Row(
                      children: [
                        Icon(Icons.shield_outlined, size: 18),
                        SizedBox(width: 8),
                        Text(
                          'Linux Firewall Rules (53330–53349/tcp, 53318 & 5353/udp)',
                          style: TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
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
                            tooltip: 'Copy ${hint.toolName} command',
                            visualDensity: VisualDensity.compact,
                            onPressed: () {
                              Clipboard.setData(ClipboardData(text: hint.command));
                              ScaffoldMessenger.of(context).showSnackBar(
                                SnackBar(
                                  content: Text('Copied ${hint.toolName} command'),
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
          FilledButton.tonalIcon(
            icon: const Icon(Icons.analytics_outlined),
            label: const Text('Export Sanitized Diagnostics'),
            onPressed: _showDiagnosticsModal,
          ),
        ],
      ),
    );
  }
}
