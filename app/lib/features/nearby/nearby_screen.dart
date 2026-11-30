import 'dart:async';
import 'dart:io';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import '../../core/linux_firewall_helper.dart';
import '../../core/windows_firewall_helper.dart';
import '../../core/pairing_code.dart';
import 'qr_scanner_screen.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:file_picker/file_picker.dart';
import 'package:qr_flutter/qr_flutter.dart';
import '../../bridge_generated/models.dart';
import '../../core/engine_controller.dart';
import '../../native_channels/platform_channels.dart';

/// Nearby screen displaying discovered LAN peers, visibility selector,
/// QR pairing modal, and manual IP connect (§10.2).
class NearbyScreen extends ConsumerStatefulWidget {
  const NearbyScreen({super.key});

  @override
  ConsumerState<NearbyScreen> createState() => _NearbyScreenState();
}

class _NearbyScreenState extends ConsumerState<NearbyScreen> {
  FfiVisibilityMode _visibility = FfiVisibilityMode.everyone;
  Timer? _visibilityRevertTimer;
  int _visibilitySecondsRemaining = 0;
  WindowsFirewallStatus _windowsFirewallStatus = WindowsFirewallStatus.notApplicable;
  bool _dismissedFirewallBanner = false;
  bool _applyingFirewallRules = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final eng = ref.read(engineServiceProvider);
      if (eng.isInitialized) eng.startDiscovery();
      _checkWindowsFirewall();
    });
  }

  Future<void> _checkWindowsFirewall() async {
    if (!Platform.isWindows) return;
    final status = await WindowsFirewallHelper.checkStatus();
    if (!mounted) return;
    setState(() => _windowsFirewallStatus = status);
  }

  Future<void> _fixWindowsFirewall() async {
    if (_applyingFirewallRules) return;
    setState(() => _applyingFirewallRules = true);
    final ok = await WindowsFirewallHelper.addFirewallRulesElevated();
    final status = await WindowsFirewallHelper.checkStatus();
    if (!mounted) return;
    setState(() {
      _applyingFirewallRules = false;
      _windowsFirewallStatus = status;
    });
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(
          ok && status == WindowsFirewallStatus.allowed
              ? 'Windows Defender Firewall rules added for SecureShare.'
              : 'Could not verify firewall rules. Try copying the netsh command into an Administrator prompt.',
        ),
      ),
    );
  }

  void _setVisibility(FfiVisibilityMode mode) {
    setState(() {
      _visibility = mode;
      _visibilityRevertTimer?.cancel();
      _visibilityRevertTimer = null;
      _visibilitySecondsRemaining = 0;
    });

    final engine = ref.read(engineServiceProvider);

    if (mode == FfiVisibilityMode.everyone) {
      // 10-minute auto-revert to Contacts (§10.2)
      _visibilitySecondsRemaining = 600;
      engine.setVisibility(mode, durationSecs: 600);
      _visibilityRevertTimer = Timer.periodic(const Duration(seconds: 1), (timer) {
        if (!mounted) {
          timer.cancel();
          return;
        }
        setState(() {
          _visibilitySecondsRemaining--;
          if (_visibilitySecondsRemaining <= 0) {
            timer.cancel();
            _visibility = FfiVisibilityMode.contacts;
            engine.setVisibility(FfiVisibilityMode.contacts);
          }
        });
      });
    } else {
      engine.setVisibility(mode);
    }
  }

  @override
  void dispose() {
    _visibilityRevertTimer?.cancel();
    super.dispose();
  }

  Widget _buildLinkBadge(FfiLinkClass linkClass) {
    Color badgeColor;
    IconData icon;

    switch (linkClass) {
      case FfiLinkClass.thunderboltOrUsb4:
        badgeColor = Colors.purple;
        icon = Icons.bolt;
        break;
      case FfiLinkClass.wiredEthernet2_5GPlus:
      case FfiLinkClass.wiredEthernet1G:
        badgeColor = Colors.green;
        icon = Icons.settings_ethernet;
        break;
      case FfiLinkClass.usbTether:
        badgeColor = Colors.teal;
        icon = Icons.usb;
        break;
      case FfiLinkClass.wifiDirectOrP2p:
        badgeColor = Colors.indigo;
        icon = Icons.wifi_tethering;
        break;
      case FfiLinkClass.wifi5or6GHz:
        badgeColor = Colors.blue;
        icon = Icons.wifi;
        break;
      case FfiLinkClass.wifi2_4GHzOrFastEthernet:
        badgeColor = Colors.orange;
        icon = Icons.wifi_2_bar;
        break;
    }

    return Chip(
      avatar: Icon(icon, size: 14, color: Colors.white),
      label: Text(
        linkClass.displayName,
        style: const TextStyle(fontSize: 11, color: Colors.white, fontWeight: FontWeight.bold),
      ),
      backgroundColor: badgeColor,
      visualDensity: VisualDensity.compact,
      padding: const EdgeInsets.symmetric(horizontal: 4),
    );
  }

  List<String> _localIpv4Addresses(SecureShareEngineService engine) {
    try {
      final ifaces = engine.scanInterfaces();
      final out = <String>[];
      for (final iface in ifaces) {
        if (iface.isExcluded) continue;
        for (final addr in iface.ipAddresses) {
          if (addr.contains('.') && !addr.startsWith('127.')) {
            out.add(addr);
          }
        }
      }
      return out;
    } catch (_) {
      return const [];
    }
  }

  void _showQrModal() {
    final engine = ref.read(engineServiceProvider);
    bool showWifiHotspot = false;
    final localIps = _localIpv4Addresses(engine);
    final primaryIp = localIps.isNotEmpty ? localIps.first : '127.0.0.1';
    final listenPort = engine.localPort > 0 ? engine.localPort : PairingCode.basePort;
    final sixDigitPin = PairingCode.encodeSixDigitPin(primaryIp, listenPort);
    final compactCode = PairingCode.encodeCompactCode(primaryIp, listenPort);
    String qrData = '';

    try {
      qrData = engine.generateQrUri(
        ssid: 'SecureShare_Direct',
        psk: 'secureshare_pass',
        sec: 'wpa2',
        ip: primaryIp,
        ttlSecs: 300,
      );
    } catch (_) {
      qrData = 'ss1://j?v=1&ip=$primaryIp&p=$listenPort';
    }

    showModalBottomSheet(
      context: context,
      isScrollControlled: true,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
      ),
      builder: (ctx) {
        return StatefulBuilder(
          builder: (ctx, setModalState) {
            final activeQr = showWifiHotspot
                // ignore: dead_code
                ? 'WIFI:S:SecureShare_Direct;T:WPA;P:secureshare_pass;;'
                : qrData;

            return Padding(
              padding: const EdgeInsets.all(24.0),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    // ignore: dead_code
                    showWifiHotspot ? 'Direct Wi-Fi Hotspot' : 'Pair Device with QR',
                    style: Theme.of(ctx).textTheme.titleLarge?.copyWith(fontWeight: FontWeight.bold),
                  ),
                  const SizedBox(height: 8),
                  Text(
                    showWifiHotspot
                        // ignore: dead_code
                        ? 'Scan to join the temporary 5 GHz network directly'
                        : 'Single-use QR code expires in 5 minutes (auto-verifies)',
                    style: const TextStyle(color: Colors.grey),
                  ),
                  const SizedBox(height: 20),
                  Container(
                    padding: const EdgeInsets.all(16),
                    decoration: BoxDecoration(
                      color: Colors.white,
                      borderRadius: BorderRadius.circular(16),
                      boxShadow: [
                        BoxShadow(
                          color: Colors.black.withValues(alpha: 0.1),
                          blurRadius: 10,
                          offset: const Offset(0, 4),
                        )
                      ],
                    ),
                    child: QrImageView(
                      data: activeQr,
                      version: QrVersions.auto,
                      size: 220.0,
                    ),
                  ),
                  const SizedBox(height: 16),
                  if (!showWifiHotspot && (sixDigitPin != null || compactCode != null))
                    Container(
                      width: double.infinity,
                      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                      decoration: BoxDecoration(
                        color: Theme.of(ctx).colorScheme.surfaceContainerHighest,
                        borderRadius: BorderRadius.circular(12),
                      ),
                      child: Row(
                        children: [
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                const Text(
                                  'Pairing Code (no camera needed)',
                                  style: TextStyle(fontSize: 11, color: Colors.grey),
                                ),
                                const SizedBox(height: 2),
                                SelectableText(
                                  sixDigitPin ?? compactCode ?? '',
                                  style: const TextStyle(
                                    fontFamily: 'monospace',
                                    fontSize: 22,
                                    fontWeight: FontWeight.bold,
                                    letterSpacing: 2,
                                  ),
                                ),
                                Text(
                                  '$primaryIp:$listenPort',
                                  style: const TextStyle(fontSize: 11, color: Colors.grey),
                                ),
                              ],
                            ),
                          ),
                          IconButton(
                            icon: const Icon(Icons.copy),
                            tooltip: 'Copy pairing code',
                            onPressed: () {
                              final code = sixDigitPin ?? compactCode ?? '';
                              Clipboard.setData(ClipboardData(text: code));
                              ScaffoldMessenger.of(context).showSnackBar(
                                SnackBar(content: Text('Copied pairing code $code')),
                              );
                            },
                          ),
                        ],
                      ),
                    ),
                  const SizedBox(height: 12),
                  Row(
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: [
                      const Text(
                        'Direct Wi-Fi hotspot (coming soon): ',
                        style: TextStyle(color: Colors.grey),
                      ),
                      Switch(
                        value: showWifiHotspot,
                        onChanged: null,
                      ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  SizedBox(
                    width: double.infinity,
                    child: OutlinedButton(
                      onPressed: () => Navigator.pop(ctx),
                      child: const Text('Close'),
                    ),
                  ),
                ],
              ),
            );
          },
        );
      },
    );
  }

  Future<void> _openQrScanner() async {
    final scanned = await Navigator.of(context).push<String>(
      MaterialPageRoute(builder: (_) => const QrScannerScreen()),
    );
    if (!mounted || scanned == null || scanned.trim().isEmpty) return;

    final raw = scanned.trim();
    if (raw.toUpperCase().startsWith('WIFI:')) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text(
            'That is a Wi-Fi network QR code — scan it with your phone\'s Camera app to join the Wi-Fi first.',
          ),
        ),
      );
      return;
    }

    final engine = ref.read(engineServiceProvider);
    final resolved = PairingCode.resolveInput(
      raw,
      localIpv4Addrs: _localIpv4Addresses(engine),
    );
    if (resolved == null) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Unrecognized QR code. Scan a SecureShare pairing QR.'),
          backgroundColor: Colors.red,
        ),
      );
      return;
    }

    final targetLabel = resolved.qrUri != null
        ? 'SecureShare Pairing QR'
        : resolved.targetAddrs.join(', ');

    final choice = await showDialog<String>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Pairing QR Scanned'),
        content: Text('Ready to send to $targetLabel. Choose what to send:'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: const Text('Cancel'),
          ),
          TextButton.icon(
            onPressed: () => Navigator.pop(ctx, 'folder'),
            icon: const Icon(Icons.folder_outlined),
            label: const Text('Folder'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(ctx, 'files'),
            child: const Text('Send Files'),
          ),
        ],
      ),
    );

    if (!mounted || choice == null) return;
    if (resolved.qrUri != null) {
      if (choice == 'folder') {
        await _pickAndSendFolder(targetAddrs: const [], qrUri: resolved.qrUri);
      } else {
        await _pickAndSendFiles(targetAddrs: const [], qrUri: resolved.qrUri);
      }
    } else {
      if (choice == 'folder') {
        await _pickAndSendFolder(targetAddrs: resolved.targetAddrs);
      } else {
        await _pickAndSendFiles(targetAddrs: resolved.targetAddrs);
      }
    }
  }

  void _showManualConnectDialog() {
    final controller = TextEditingController();
    final engine = ref.read(engineServiceProvider);
    final localIps = _localIpv4Addresses(engine);
    String? errorText;

    showDialog(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setDialogState) {
          void submit({required bool folder}) {
            final resolved = PairingCode.resolveInput(
              controller.text,
              localIpv4Addrs: localIps,
            );
            if (resolved == null) {
              setDialogState(() {
                errorText = 'Enter a valid 6-digit PIN (e.g. 084-073), SS- code, or ip:port.';
              });
              return;
            }
            Navigator.pop(ctx);
            if (resolved.qrUri != null) {
              if (folder) {
                _pickAndSendFolder(targetAddrs: const [], qrUri: resolved.qrUri);
              } else {
                _pickAndSendFiles(targetAddrs: const [], qrUri: resolved.qrUri);
              }
            } else if (resolved.targetAddrs.isNotEmpty) {
              if (folder) {
                _pickAndSendFolder(targetAddrs: resolved.targetAddrs);
              } else {
                _pickAndSendFiles(targetAddrs: resolved.targetAddrs);
              }
            }
          }

          return AlertDialog(
            title: const Text('Connect by Code or IP'),
            content: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                TextField(
                  controller: controller,
                  autofocus: true,
                  decoration: InputDecoration(
                    labelText: '6-digit PIN, SS- code, or ip:port',
                    hintText: '084-073 or 192.168.1.100:53330',
                    errorText: errorText,
                  ),
                  keyboardType: TextInputType.url,
                  onChanged: (_) {
                    if (errorText != null) {
                      setDialogState(() => errorText = null);
                    }
                  },
                ),
                const SizedBox(height: 8),
                const Text(
                  'Tip: Open "Show Pairing QR" on the receiving device to see its 6-digit code.',
                  style: TextStyle(fontSize: 11, color: Colors.grey),
                ),
              ],
            ),
            actions: [
              TextButton(onPressed: () => Navigator.pop(ctx), child: const Text('Cancel')),
              TextButton.icon(
                icon: const Icon(Icons.drive_folder_upload_outlined, size: 18),
                label: const Text('Folder'),
                onPressed: () => submit(folder: true),
              ),
              ElevatedButton(
                onPressed: () => submit(folder: false),
                child: const Text('Send Files'),
              ),
            ],
          );
        },
      ),
    );
  }

  Future<void> _pickAndSendFiles({required List<String> targetAddrs, String? qrUri}) async {
    List<String> validPaths;
    if (Platform.isAndroid) {
      validPaths = await SecureSharePlatformChannel.pickFilesZeroCopy();
    } else {
      final result = await FilePicker.platform.pickFiles(allowMultiple: true);
      if (result == null || result.paths.isEmpty) return;
      validPaths = result.paths.whereType<String>().toList();
    }
    if (validPaths.isEmpty) return;

    final engine = ref.read(engineServiceProvider);
    try {
      final session = engine.sendFiles(
        targetAddrs: targetAddrs,
        paths: validPaths,
        qrUri: qrUri,
      );
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Starting transfer session #$session...')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Failed to initiate transfer: $e'), backgroundColor: Colors.red),
        );
      }
    }
  }

  Future<void> _pickAndSendFolder({required List<String> targetAddrs, String? qrUri}) async {
    String? pickedDir;
    if (Platform.isAndroid) {
      pickedDir = await SecureSharePlatformChannel.pickDirectoryZeroCopy();
    } else {
      pickedDir = await FilePicker.platform.getDirectoryPath();
    }
    if (pickedDir == null || pickedDir.isEmpty) return;

    final engine = ref.read(engineServiceProvider);
    try {
      final session = engine.sendFiles(
        targetAddrs: targetAddrs,
        paths: [pickedDir],
        qrUri: qrUri,
      );
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Starting folder transfer session #$session...')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Failed to initiate folder transfer: $e'), backgroundColor: Colors.red),
        );
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final peers = ref.watch(peersProvider);



    return Scaffold(
      appBar: AppBar(
        title: const Text('Nearby Devices', style: TextStyle(fontWeight: FontWeight.bold)),
        actions: [
          if (Platform.isAndroid)
            IconButton(
              icon: const Icon(Icons.qr_code_scanner),
              tooltip: 'Scan Pairing QR',
              onPressed: _openQrScanner,
            ),
          IconButton(
            icon: const Icon(Icons.qr_code_2),
            tooltip: 'Show Pairing QR',
            onPressed: _showQrModal,
          ),
          IconButton(
            icon: const Icon(Icons.add_link),
            tooltip: 'Connect to IP',
            onPressed: _showManualConnectDialog,
          ),
        ],
      ),
      body: Column(
        children: [
          if (Platform.isWindows &&
              !_dismissedFirewallBanner &&
              (_windowsFirewallStatus == WindowsFirewallStatus.missing ||
                  _windowsFirewallStatus == WindowsFirewallStatus.blocked))
            Card(
              margin: const EdgeInsets.fromLTRB(12, 12, 12, 0),
              color: Theme.of(context).colorScheme.errorContainer,
              child: Padding(
                padding: const EdgeInsets.all(12),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Icon(
                          Icons.shield_outlined,
                          size: 18,
                          color: Theme.of(context).colorScheme.onErrorContainer,
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            _windowsFirewallStatus == WindowsFirewallStatus.blocked
                                ? 'Windows Defender Firewall is blocking SecureShare ports'
                                : 'Windows Defender Firewall rules missing for SecureShare',
                            style: TextStyle(
                              fontWeight: FontWeight.bold,
                              color: Theme.of(context).colorScheme.onErrorContainer,
                            ),
                          ),
                        ),
                        IconButton(
                          icon: const Icon(Icons.close, size: 18),
                          tooltip: 'Dismiss',
                          visualDensity: VisualDensity.compact,
                          onPressed: () => setState(() => _dismissedFirewallBanner = true),
                        ),
                      ],
                    ),
                    const SizedBox(height: 4),
                    Text(
                      'Allow TCP 53330-53349 and UDP 53318/5353 on Private networks so nearby devices can discover and connect to this PC.',
                      style: TextStyle(
                        fontSize: 12,
                        color: Theme.of(context).colorScheme.onErrorContainer,
                      ),
                    ),
                    const SizedBox(height: 8),
                    Wrap(
                      spacing: 8,
                      runSpacing: 8,
                      children: [
                        FilledButton.icon(
                          onPressed: _applyingFirewallRules ? null : _fixWindowsFirewall,
                          icon: _applyingFirewallRules
                              ? const SizedBox(
                                  width: 14,
                                  height: 14,
                                  child: CircularProgressIndicator(strokeWidth: 2),
                                )
                              : const Icon(Icons.admin_panel_settings, size: 16),
                          label: const Text('Allow Ports'),
                        ),
                        OutlinedButton.icon(
                          onPressed: () {
                            Clipboard.setData(
                              const ClipboardData(
                                text: WindowsFirewallHelper.manualNetshCommand,
                              ),
                            );
                            ScaffoldMessenger.of(context).showSnackBar(
                              const SnackBar(
                                content: Text('Copied netsh firewall command to clipboard'),
                              ),
                            );
                          },
                          icon: const Icon(Icons.copy, size: 16),
                          label: const Text('Copy netsh Command'),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          // Visibility Mode Selector Card
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
            margin: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: Theme.of(context).colorScheme.surfaceContainerHighest.withValues(alpha: 0.4),
              borderRadius: BorderRadius.circular(16),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                  children: [
                    const Text('Visibility:', style: TextStyle(fontWeight: FontWeight.bold)),
                    DropdownButton<FfiVisibilityMode>(
                      value: _visibility,
                      underline: const SizedBox(),
                      onChanged: (mode) {
                        if (mode != null) _setVisibility(mode);
                      },
                      items: const [
                        DropdownMenuItem(
                          value: FfiVisibilityMode.contacts,
                          child: Text('Contacts Only (Default)'),
                        ),
                        DropdownMenuItem(
                          value: FfiVisibilityMode.everyone,
                          child: Text('Everyone (10 Min)'),
                        ),
                        DropdownMenuItem(
                          value: FfiVisibilityMode.hidden,
                          child: Text('Hidden'),
                        ),
                      ],
                    ),
                  ],
                ),
                if (_visibility == FfiVisibilityMode.everyone && _visibilitySecondsRemaining > 0)
                  Padding(
                    padding: const EdgeInsets.only(top: 4.0),
                    child: Text(
                      'Reverting to Contacts in ${_visibilitySecondsRemaining ~/ 60}m ${_visibilitySecondsRemaining % 60}s',
                      style: const TextStyle(fontSize: 12, color: Colors.orange, fontWeight: FontWeight.bold),
                    ),
                  ),
              ],
            ),
          ),

          // Peers List
          Expanded(
            child: peers.isEmpty
                ? Center(
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        const CircularProgressIndicator(),
                        const SizedBox(height: 16),
                        const Text(
                          'Looking for nearby devices...',
                          style: TextStyle(fontSize: 16, color: Colors.grey),
                        ),
                        const SizedBox(height: 8),
                        TextButton.icon(
                          icon: const Icon(Icons.qr_code),
                          label: const Text('Show QR code to pair'),
                          onPressed: _showQrModal,
                        ),
                        if (Platform.isLinux) ...[
                          const SizedBox(height: 16),
                          Builder(
                            builder: (ctx) {
                              final hint = LinuxFirewallHint.detectPreferred();
                              return ConstrainedBox(
                                constraints: const BoxConstraints(maxWidth: 460),
                                child: Card(
                                  margin: const EdgeInsets.symmetric(horizontal: 16),
                                  color: Theme.of(ctx).colorScheme.surfaceContainerHighest,
                                  child: Padding(
                                    padding: const EdgeInsets.all(12),
                                    child: Column(
                                      crossAxisAlignment: CrossAxisAlignment.start,
                                      children: [
                                        Row(
                                          children: [
                                            const Icon(Icons.shield_outlined, size: 16),
                                            const SizedBox(width: 6),
                                            Expanded(
                                              child: Text(
                                                'Linux firewall blocking discovery? (${hint.toolName})',
                                                style: const TextStyle(
                                                  fontSize: 12,
                                                  fontWeight: FontWeight.bold,
                                                ),
                                              ),
                                            ),
                                            IconButton(
                                              icon: const Icon(Icons.copy, size: 16),
                                              tooltip: 'Copy firewall command',
                                              visualDensity: VisualDensity.compact,
                                              onPressed: () {
                                                Clipboard.setData(
                                                  ClipboardData(text: hint.command),
                                                );
                                                ScaffoldMessenger.of(ctx).showSnackBar(
                                                  const SnackBar(
                                                    content: Text('Firewall command copied to clipboard'),
                                                  ),
                                                );
                                              },
                                            ),
                                          ],
                                        ),
                                        const SizedBox(height: 4),
                                        SelectableText(
                                          hint.command,
                                          style: const TextStyle(
                                            fontFamily: 'monospace',
                                            fontSize: 11,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                              );
                            },
                          ),
                        ],
                      ],
                    ),
                  )
                : ListView.separated(
                    padding: const EdgeInsets.all(12),
                    itemCount: peers.length,
                    separatorBuilder: (_, __) => const Divider(height: 1),
                    itemBuilder: (ctx, idx) {
                      final peer = peers[idx];
                      return ListTile(
                        key: ValueKey(peer.peerIdHex),
                        leading: CircleAvatar(
                          child: Icon(peer.deviceClass == 'phone' ? Icons.phone_android : Icons.computer),
                        ),
                        title: Text(peer.displayName, style: const TextStyle(fontWeight: FontWeight.bold)),
                        subtitle: Row(
                          children: [
                            _buildLinkBadge(peer.linkClass),
                            const SizedBox(width: 8),
                            Text(
                              peer.addresses.isNotEmpty ? peer.addresses.first : '',
                              style: const TextStyle(fontSize: 12, color: Colors.grey),
                            ),
                          ],
                        ),
                        trailing: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            IconButton(
                              icon: const Icon(Icons.drive_folder_upload_outlined),
                              tooltip: 'Send Folder',
                              onPressed: () => _pickAndSendFolder(targetAddrs: peer.addresses),
                            ),
                            ElevatedButton.icon(
                              icon: const Icon(Icons.send, size: 16),
                              label: const Text('Send'),
                              onPressed: () => _pickAndSendFiles(targetAddrs: peer.addresses),
                            ),
                          ],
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

