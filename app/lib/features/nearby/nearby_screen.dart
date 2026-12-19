// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'dart:convert';
import 'dart:io';
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import '../../core/linux_firewall_helper.dart';
import '../../core/windows_firewall_helper.dart';
import '../../core/pairing_code.dart';
import '../../core/peer_sorting.dart';
import 'qr_scanner_screen.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../l10n/l10n.dart';
import '../../core/app_theme.dart';
import '../../core/brand_config.dart';
import 'package:file_picker/file_picker.dart';
import 'package:qr_flutter/qr_flutter.dart';
import '../../bridge_generated/models.dart';
import '../../core/engine_controller.dart';
import '../../core/quick_text_helper.dart';
import '../../core/share_intent_model.dart';
import '../../native_channels/platform_channels.dart';
import '../../core/speed_units.dart';
import '../../core/connection_diagnostics.dart';

/// Nearby screen displaying discovered LAN peers, visibility selector,
/// QR pairing modal, and manual IP connect (§10.2).
class NearbyScreen extends ConsumerStatefulWidget {
  const NearbyScreen({super.key});

  @override
  ConsumerState<NearbyScreen> createState() => _NearbyScreenState();
}

class _NearbyScreenState extends ConsumerState<NearbyScreen> {
  FfiVisibilityMode _visibility = FfiVisibilityMode.contacts;
  FfiVisibilityMode _lastVisibleMode = FfiVisibilityMode.contacts;
  int _visibilitySecondsRemaining = 0;
  StreamSubscription<FfiVisibilityMode>? _visibilitySub;
  StreamSubscription<int>? _visibilityCountdownSub;
  WindowsFirewallStatus _windowsFirewallStatus = WindowsFirewallStatus.notApplicable;
  bool _dismissedFirewallBanner = false;
  bool _applyingFirewallRules = false;

  @override
  void initState() {
    super.initState();
    final initialEngine = ref.read(engineServiceProvider);
    _visibility = initialEngine.activeVisibility;
    _visibilitySecondsRemaining = initialEngine.visibilitySecondsRemaining;
    if (_visibility != FfiVisibilityMode.hidden) {
      _lastVisibleMode = _visibility;
    }
    _visibilitySub = initialEngine.visibilityStream.listen((mode) {
      if (!mounted) return;
      final remaining = initialEngine.visibilitySecondsRemaining;
      if (_visibility == mode && _visibilitySecondsRemaining == remaining) return;
      setState(() {
        _visibility = mode;
        _visibilitySecondsRemaining = remaining;
        if (mode != FfiVisibilityMode.hidden) {
          _lastVisibleMode = mode;
        }
      });
    });
    _visibilityCountdownSub = initialEngine.visibilityCountdownStream.listen((secs) {
      if (!mounted || _visibilitySecondsRemaining == secs) return;
      setState(() {
        _visibilitySecondsRemaining = secs;
      });
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final eng = ref.read(engineServiceProvider);
      if (mounted &&
          (_visibility != eng.activeVisibility ||
              _visibilitySecondsRemaining != eng.visibilitySecondsRemaining)) {
        setState(() {
          _visibility = eng.activeVisibility;
          _visibilitySecondsRemaining = eng.visibilitySecondsRemaining;
          if (_visibility != FfiVisibilityMode.hidden) {
            _lastVisibleMode = _visibility;
          }
        });
      }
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
              ? 'Windows Defender Firewall rules added for PeerBolt.'
              : 'Could not verify firewall rules. Try copying the netsh command into an Administrator prompt.',
        ),
      ),
    );
  }

  void _setVisibility(FfiVisibilityMode mode) {
    final engine = ref.read(engineServiceProvider);
    engine.setVisibility(mode);
    setState(() {
      if (mode != FfiVisibilityMode.hidden) {
        _lastVisibleMode = mode;
      }
      _visibility = engine.activeVisibility;
      _visibilitySecondsRemaining = engine.visibilitySecondsRemaining;
    });
  }

  @override
  void dispose() {
    _visibilitySub?.cancel();
    _visibilityCountdownSub?.cancel();
    super.dispose();
  }

  Widget _buildLinkBadge(FfiLinkClass linkClass) {
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final pb = context.pbColors;
    final cs = Theme.of(context).colorScheme;
    final Color badgeColor;
    final IconData icon;

    switch (linkClass) {
      case FfiLinkClass.thunderboltOrUsb4:
        badgeColor = isDark ? const Color(0xFFC084FC) : const Color(0xFF7E22CE);
        icon = Icons.bolt_rounded;
        break;
      case FfiLinkClass.wiredEthernet2_5GPlus:
      case FfiLinkClass.wiredEthernet1G:
        badgeColor = pb.success;
        icon = Icons.settings_ethernet_rounded;
        break;
      case FfiLinkClass.usbTether:
        badgeColor = cs.secondary;
        icon = Icons.usb_rounded;
        break;
      case FfiLinkClass.wifiDirectOrP2p:
        badgeColor = isDark ? const Color(0xFF818CF8) : const Color(0xFF4338CA);
        icon = Icons.wifi_tethering_rounded;
        break;
      case FfiLinkClass.wifi5or6GHz:
        badgeColor = cs.primary;
        icon = Icons.wifi_rounded;
        break;
      case FfiLinkClass.wifi2_4GHzOrFastEthernet:
        badgeColor = pb.warning;
        icon = Icons.wifi_2_bar_rounded;
        break;
    }

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
      decoration: BoxDecoration(
        color: badgeColor.withValues(alpha: isDark ? 0.18 : 0.11),
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: badgeColor.withValues(alpha: isDark ? 0.36 : 0.26)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 13, color: badgeColor),
          const SizedBox(width: 4),
          Text(
            linkClass.displayName,
            style: TextStyle(
              fontSize: 11,
              color: badgeColor,
              fontWeight: FontWeight.w600,
            ),
          ),
        ],
      ),
    );
  }

  static bool _isExcludedDartIfaceName(String name) {
    final lower = name.toLowerCase();
    return lower == 'lo' ||
        lower == 'lo0' ||
        lower.startsWith('loopback') ||
        lower.startsWith('rmnet') ||
        lower.startsWith('ccmni') ||
        lower.startsWith('v4-rmnet') ||
        lower.startsWith('pdp_ip') ||
        lower.startsWith('tun') ||
        lower.startsWith('utun') ||
        lower.startsWith('ppp') ||
        lower.startsWith('wg') ||
        lower.startsWith('tailscale') ||
        lower.startsWith('docker') ||
        lower.startsWith('br-') ||
        (lower.startsWith('veth') && !lower.startsWith('vethernet')) ||
        (lower.startsWith('vethernet') &&
            (lower.contains('wsl') ||
                lower.contains('default switch') ||
                lower.contains('multipass') ||
                lower.contains('vnetwork') ||
                lower.contains('docker') ||
                lower.contains('(nat)') ||
                lower.contains('internal switch') ||
                lower.contains('(internal)') ||
                lower.contains('minikube') ||
                lower.contains('podman') ||
                lower.contains('vbox') ||
                lower.contains('vmware'))) ||
        lower.contains('multipass') ||
        lower.contains('virtualbox') ||
        lower.contains('vmware') ||
        lower.startsWith('virbr') ||
        lower.startsWith('vmnet') ||
        lower.startsWith('vboxnet') ||
        lower.startsWith('awdl') ||
        lower.startsWith('llw') ||
        lower.startsWith('anpi');
  }

  /// Returns active LAN IPv4 entries as `ip/prefix` CIDRs (or bare `ip` if prefix unknown).
  List<String> _localIpv4CidrsSync(PeerBoltEngineService engine) {
    try {
      final ifaces = engine.scanInterfaces();
      final out = <String>[];
      final seenIps = <String>{};
      for (final iface in ifaces) {
        if (iface.isExcluded) continue;
        final source = iface.ipv4Cidrs.isNotEmpty ? iface.ipv4Cidrs : iface.ipAddresses;
        for (final entry in source) {
          final ipOnly = entry.split('/').first;
          if (PairingCode.isUsableLanIpv4(ipOnly) && seenIps.add(ipOnly)) {
            out.add(entry);
          }
        }
      }
      return out;
    } catch (_) {
      return const [];
    }
  }

  /// Async resolver that falls back to `dart:io` `NetworkInterface.list` if Rust
  /// interface scanning returned empty (e.g. during transient Android Wi-Fi bring-up).
  Future<List<String>> _resolveLocalIpv4Cidrs(PeerBoltEngineService engine) async {
    final fromEngine = _localIpv4CidrsSync(engine);
    if (fromEngine.isNotEmpty) return fromEngine;

    try {
      final dartIfaces = await NetworkInterface.list(
        includeLoopback: false,
        includeLinkLocal: false,
        type: InternetAddressType.IPv4,
      );
      final out = <String>[];
      final seen = <String>{};
      for (final iface in dartIfaces) {
        if (_isExcludedDartIfaceName(iface.name)) continue;
        for (final addr in iface.addresses) {
          final ip = addr.address;
          if (PairingCode.isUsableLanIpv4(ip) && seen.add(ip)) {
            out.add(ip);
          }
        }
      }
      return out;
    } catch (_) {
      return const [];
    }
  }

  Future<void> _showQrModal() async {
    final engine = ref.read(engineServiceProvider);
    List<String> localCidrs = await _resolveLocalIpv4Cidrs(engine);
    if (!mounted) return;

    int selectedIndex = 0;
    final listenPort = engine.localPort > 0 ? engine.localPort : PairingCode.basePort;

    String buildQrForIp(String ip) {
      try {
        return engine.generateQrUri(
          ssid: 'PeerBolt_Direct',
          psk: 'peerbolt_pass',
          sec: 'wpa2',
          ip: ip,
          ttlSecs: 300,
        );
      } catch (_) {
        return 'peerbolt://j?v=1&ip=$ip&p=$listenPort';
      }
    }

    String? cachedIp;
    String cachedQr = '';
    LocalOnlyHotspotInfo? hotspot;
    bool hotspotBusy = false;
    bool showWifiQr = false;
    String? hotspotError;

    showModalBottomSheet(
      context: context,
      isScrollControlled: true,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
      ),
      builder: (ctx) {
        return StatefulBuilder(
          builder: (ctx, setModalState) {
            final hasLan = localCidrs.isNotEmpty;
            if (selectedIndex >= localCidrs.length) selectedIndex = 0;
            final activeEntry = hasLan ? localCidrs[selectedIndex] : null;
            final primaryIp = activeEntry?.split('/').first;
            final prefixLen = (activeEntry != null && activeEntry.contains('/'))
                ? int.tryParse(activeEntry.split('/').last)
                : null;
            final isWideSubnet = prefixLen != null && prefixLen < 24;

            final activeIp =
                (hotspot?.ip != null && hotspot!.ip!.isNotEmpty) ? hotspot!.ip : primaryIp;
            final cacheKey =
                '${activeIp ?? ''}|${hotspot?.ssid ?? ''}|${hotspot?.passphrase ?? ''}';
            if (activeIp != null && cacheKey != cachedIp) {
              cachedIp = cacheKey;
              if (hotspot != null) {
                try {
                  cachedQr = engine.generateQrUri(
                    ssid: hotspot!.ssid,
                    psk: hotspot!.passphrase,
                    sec: hotspot!.security,
                    ip: activeIp,
                    ttlSecs: 300,
                  );
                } catch (_) {
                  cachedQr = 'peerbolt://j?v=1&ip=$activeIp&p=$listenPort';
                }
              } else {
                cachedQr = buildQrForIp(activeIp);
              }
            }
            final wifiFallbackQr = hotspot != null
                ? formatStandardWifiQr(
                    ssid: hotspot!.ssid,
                    passphrase: hotspot!.passphrase,
                    security: hotspot!.security,
                  )
                : '';
            final displayedQr =
                (hotspot != null && (showWifiQr || cachedQr.isEmpty))
                    ? wifiFallbackQr
                    : cachedQr;

            final sixDigitPin = activeIp != null
                ? PairingCode.encodeSixDigitPin(activeIp, listenPort)
                : null;
            final compactCode = activeIp != null
                ? PairingCode.encodeCompactCode(activeIp, listenPort)
                : null;

            return SafeArea(
              child: SingleChildScrollView(
              padding: EdgeInsets.fromLTRB(24, 24, 24, 24 + MediaQuery.of(ctx).viewInsets.bottom),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    ctx.l10n.nearbyPairDeviceTitle,
                    style: Theme.of(ctx).textTheme.titleLarge?.copyWith(fontWeight: FontWeight.bold),
                  ),
                  if (engine.localPeerIdHex.isNotEmpty) ...[
                    const SizedBox(height: 6),
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
                      decoration: BoxDecoration(
                        color: Theme.of(ctx).colorScheme.surfaceContainerHighest,
                        borderRadius: BorderRadius.circular(12),
                      ),
                      child: Text(
                        '${engine.currentSettings.deviceName} • ID ${PeerBoltEngineService.formatShortPeerId(engine.localPeerIdHex)}',
                        style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
                      ),
                    ),
                  ],
                  const SizedBox(height: 8),
                  Text(
                    hasLan
                        ? 'Single-use QR code expires in 5 minutes (auto-verifies)'
                        : 'Connect to Wi-Fi, Ethernet, or a Hotspot to generate a pairing code',
                    textAlign: TextAlign.center,
                    style: const TextStyle(color: Colors.grey),
                  ),
                  if (Platform.isAndroid) ...[
                    const SizedBox(height: 12),
                    Row(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        FilledButton.tonalIcon(
                          icon: hotspotBusy
                              ? const SizedBox(
                                  width: 14,
                                  height: 14,
                                  child: CircularProgressIndicator(strokeWidth: 2),
                                )
                              : Icon(
                                  hotspot == null
                                      ? Icons.wifi_tethering
                                      : Icons.portable_wifi_off,
                                ),
                          label: Text(
                            hotspot == null
                                ? 'Create Direct Hotspot'
                                : 'Stop Direct Hotspot',
                          ),
                          onPressed: hotspotBusy
                              ? null
                              : () async {
                                  setModalState(() {
                                    hotspotBusy = true;
                                    hotspotError = null;
                                  });
                                  try {
                                    if (hotspot == null) {
                                      final info = await PeerBoltPlatformChannel
                                          .startLocalOnlyHotspot();
                                      final updated = await _resolveLocalIpv4Cidrs(engine);
                                      if (!ctx.mounted) return;
                                      setModalState(() {
                                        hotspot = info;
                                        if (updated.isNotEmpty) localCidrs = updated;
                                        cachedIp = null;
                                        hotspotBusy = false;
                                      });
                                    } else {
                                      await PeerBoltPlatformChannel.stopLocalOnlyHotspot();
                                      if (!ctx.mounted) return;
                                      setModalState(() {
                                        hotspot = null;
                                        showWifiQr = false;
                                        cachedIp = null;
                                        hotspotBusy = false;
                                      });
                                    }
                                  } catch (e) {
                                    if (!ctx.mounted) return;
                                    setModalState(() {
                                      hotspotBusy = false;
                                      hotspotError =
                                          e.toString().replaceFirst('Exception: ', '');
                                    });
                                  }
                                },
                        ),
                      ],
                    ),
                    if (hotspotError != null) ...[
                      const SizedBox(height: 6),
                      Text(
                        hotspotError!,
                        textAlign: TextAlign.center,
                        style: const TextStyle(fontSize: 11.5, color: Colors.red),
                      ),
                    ],
                    if (hotspot != null) ...[
                      const SizedBox(height: 8),
                      SegmentedButton<bool>(
                        segments: [
                          ButtonSegment<bool>(
                            value: false,
                            label: Text(ctx.l10n.nearbyPeerBoltQr, style: const TextStyle(fontSize: 11)),
                          ),
                          ButtonSegment<bool>(
                            value: true,
                            label: Text(ctx.l10n.nearbyWifiJoinQr, style: const TextStyle(fontSize: 11)),
                          ),
                        ],
                        selected: {showWifiQr},
                        onSelectionChanged: (sel) =>
                            setModalState(() => showWifiQr = sel.first),
                      ),
                      const SizedBox(height: 6),
                      Text(
                        ctx.l10n.nearbyHotspotBanner(
                          hotspot!.ssid,
                          hotspot!.band,
                          hotspot!.passphrase,
                        ),
                        textAlign: TextAlign.center,
                        style: const TextStyle(fontSize: 11, fontFamily: 'monospace'),
                      ),
                    ],
                  ],
                  const SizedBox(height: 18),
                  if (!hasLan && hotspot == null) ...[
                    Container(
                      width: double.infinity,
                      padding: const EdgeInsets.all(16),
                      decoration: BoxDecoration(
                        color: Colors.orange.withValues(alpha: 0.12),
                        borderRadius: BorderRadius.circular(14),
                        border: Border.all(color: Colors.orange.withValues(alpha: 0.4)),
                      ),
                      child: Column(
                        children: [
                          Icon(Icons.wifi_off_rounded, size: 42, color: Colors.orange.shade800),
                          const SizedBox(height: 10),
                          Text(
                            ctx.l10n.nearbyNoLocalAddressTitle,
                            style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 15),
                            textAlign: TextAlign.center,
                          ),
                          const SizedBox(height: 6),
                          Text(
                            ctx.l10n.nearbyNoLocalAddressBody,
                            textAlign: TextAlign.center,
                            style: TextStyle(
                              fontSize: 12,
                              color: Theme.of(ctx).colorScheme.onSurfaceVariant,
                            ),
                          ),
                          const SizedBox(height: 12),
                          FilledButton.icon(
                            icon: const Icon(Icons.refresh),
                            label: Text(ctx.l10n.nearbyRefreshNetwork),
                            onPressed: () async {
                              final updated = await _resolveLocalIpv4Cidrs(engine);
                              if (!ctx.mounted) return;
                              setModalState(() {
                                localCidrs = updated;
                                selectedIndex = 0;
                                cachedIp = null;
                              });
                            },
                          ),
                        ],
                      ),
                    ),
                  ] else ...[
                    if (localCidrs.length > 1) ...[
                      Wrap(
                        spacing: 8,
                        runSpacing: 4,
                        alignment: WrapAlignment.center,
                        children: [
                          for (int i = 0; i < localCidrs.length; i++)
                            ChoiceChip(
                              label: Text(
                                localCidrs[i].split('/').first,
                                style: const TextStyle(fontSize: 11),
                              ),
                              selected: i == selectedIndex,
                              onSelected: (_) => setModalState(() => selectedIndex = i),
                            ),
                        ],
                      ),
                      const SizedBox(height: 12),
                    ],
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
                        data: displayedQr,
                        version: QrVersions.auto,
                        size: 210.0,
                      ),
                    ),
                    const SizedBox(height: 14),
                    if (sixDigitPin != null || compactCode != null)
                      Container(
                        width: double.infinity,
                        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                        decoration: BoxDecoration(
                          color: Theme.of(ctx).colorScheme.surfaceContainerHighest,
                          borderRadius: BorderRadius.circular(12),
                        ),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Row(
                              children: [
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment: CrossAxisAlignment.start,
                                    children: [
                                      Text(
                                        isWideSubnet
                                            ? 'LAN PIN (same /$prefixLen Wi-Fi)'
                                            : 'Pairing Code (no camera needed)',
                                        style: const TextStyle(fontSize: 11, color: Colors.grey),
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
                                        '${activeIp ?? ''}:$listenPort${prefixLen != null ? ' (/$prefixLen)' : ''}',
                                        style: const TextStyle(fontSize: 11, color: Colors.grey),
                                      ),
                                    ],
                                  ),
                                ),
                                IconButton(
                                  icon: const Icon(Icons.copy),
                                  tooltip: ctx.l10n.nearbyCopyPairingCode,
                                  onPressed: () {
                                    final code = sixDigitPin ?? compactCode ?? '';
                                    Clipboard.setData(ClipboardData(text: code));
                                    ScaffoldMessenger.of(context).showSnackBar(
                                      SnackBar(content: Text(context.l10n.nearbyCopiedPairingCode(code))),
                                    );
                                  },
                                ),
                              ],
                            ),
                            if (sixDigitPin != null && compactCode != null) ...[
                              const Divider(height: 12),
                              Row(
                                children: [
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment: CrossAxisAlignment.start,
                                      children: [
                                        Text(
                                          ctx.l10n.nearbyFullIpCodeHint,
                                          style: const TextStyle(fontSize: 10, color: Colors.grey),
                                        ),
                                        SelectableText(
                                          compactCode,
                                          style: const TextStyle(
                                            fontFamily: 'monospace',
                                            fontSize: 13,
                                            fontWeight: FontWeight.w600,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                  IconButton(
                                    icon: const Icon(Icons.copy_all_outlined, size: 18),
                                    tooltip: ctx.l10n.nearbyCopyFullIpCode,
                                    onPressed: () {
                                      Clipboard.setData(ClipboardData(text: compactCode));
                                      ScaffoldMessenger.of(context).showSnackBar(
                                        SnackBar(content: Text(context.l10n.nearbyCopiedFullIpCode(compactCode))),
                                      );
                                    },
                                  ),
                                ],
                              ),
                            ],
                          ],
                        ),
                      ),
                  ],
                  const SizedBox(height: 14),
                  SizedBox(
                    width: double.infinity,
                    child: OutlinedButton(
                      onPressed: () => Navigator.pop(ctx),
                      child: Text(ctx.l10n.actionClose),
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

  Future<void> _openQrScanner() async {
    final scanned = await Navigator.of(context).push<String>(
      MaterialPageRoute(builder: (_) => const QrScannerScreen()),
    );
    if (!mounted || scanned == null || scanned.trim().isEmpty) return;

    final raw = scanned.trim();
    if (raw.toUpperCase().startsWith('WIFI:')) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(context.l10n.nearbyWifiQrHint),
        ),
      );
      return;
    }

    final engine = ref.read(engineServiceProvider);
    final localCidrs = await _resolveLocalIpv4Cidrs(engine);
    if (!mounted) return;
    final resolved = PairingCode.resolveInput(
      raw,
      localIpv4Addrs: localCidrs,
    );
    if (resolved == null) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(context.l10n.nearbyUnrecognizedQr),
          backgroundColor: Colors.red,
        ),
      );
      return;
    }

    final targetLabel = resolved.qrUri != null
        ? 'PeerBolt Pairing QR'
        : resolved.targetAddrs.join(', ');

    List<String> qrProbeAddrs = resolved.targetAddrs;
    if (qrProbeAddrs.isEmpty && resolved.qrUri != null) {
      final qp = Uri.tryParse(resolved.qrUri!)?.queryParameters;
      final ip = qp?['ip']?.trim();
      final port = qp?['port']?.trim() ?? qp?['p']?.trim() ?? '${PairingCode.basePort}';
      if (ip != null && ip.isNotEmpty) {
        qrProbeAddrs = [ip.contains(':') ? '[$ip]:$port' : '$ip:$port'];
      }
    }

    bool probing = false;
    FfiPeerProbeResult? probeResult;
    String? probeError;

    final choice = await showDialog<String>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setDialogState) {
          Future<void> testQrConnection() async {
            if (qrProbeAddrs.isEmpty) {
              setDialogState(() => probeError = 'No reachable IP/port found in QR code.');
              return;
            }
            setDialogState(() {
              probing = true;
              probeError = null;
              probeResult = null;
            });
            try {
              final res = await engine.probePeer(targetAddrs: qrProbeAddrs);
              if (!ctx.mounted) return;
              setDialogState(() {
                probing = false;
                probeResult = res;
              });
            } catch (e) {
              if (!ctx.mounted) return;
              setDialogState(() {
                probing = false;
                probeError = 'Unreachable: ${e.toString().replaceFirst('Exception: ', '')}';
              });
            }
          }

          return AlertDialog(
            title: Text(ctx.l10n.nearbyPairingQrScannedTitle),
            content: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(ctx.l10n.nearbyReadyToConnect(targetLabel)),
                const SizedBox(height: 12),
                OutlinedButton.icon(
                  onPressed: probing ? null : testQrConnection,
                  icon: probing
                      ? const SizedBox(
                          width: 14,
                          height: 14,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        )
                      : const Icon(Icons.network_check, size: 18),
                  label: Text(probing ? 'Testing...' : 'Test Connection'),
                ),
                if (probeResult != null) ...[
                  const SizedBox(height: 10),
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                    decoration: BoxDecoration(
                      color: Colors.green.withValues(alpha: 0.12),
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: Row(
                      children: [
                        const Icon(Icons.check_circle, size: 16, color: Colors.green),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            ctx.l10n.nearbyReachablePeer(
                              (probeResult!.displayName?.isNotEmpty ?? false)
                                  ? probeResult!.displayName!
                                  : ctx.l10n.nearbyPeerFallback,
                              probeResult!.rttMs,
                              probeResult!.resolvedAddr,
                            ),
                            style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w500),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
                if (probeError != null) ...[
                  const SizedBox(height: 10),
                  Text(
                    probeError!,
                    style: const TextStyle(fontSize: 12, color: Colors.red),
                  ),
                ],
              ],
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(ctx),
                child: Text(ctx.l10n.actionCancel),
              ),
              TextButton.icon(
                onPressed: () => Navigator.pop(ctx, 'pair'),
                icon: const Icon(Icons.verified_user_outlined),
                label: Text(ctx.l10n.nearbyPairOnly),
              ),
              TextButton.icon(
                onPressed: () => Navigator.pop(ctx, 'folder'),
                icon: const Icon(Icons.folder_outlined),
                label: Text(ctx.l10n.nearbyFolderAction),
              ),
              FilledButton(
                onPressed: () => Navigator.pop(ctx, 'files'),
                child: Text(ctx.l10n.nearbySendFilesAction),
              ),
            ],
          );
        },
      ),
    );

    if (!mounted || choice == null) return;
    if (choice == 'pair') {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.nearbyConnectingForPairing)),
      );
      try {
        final session = await engine.pairPeer(
          targetAddrs: resolved.qrUri != null ? const [] : resolved.targetAddrs,
          qrUri: resolved.qrUri,
        );
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(context.l10n.nearbyStartingPairingSession(session))),
          );
        }
      } catch (e) {
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(context.l10n.nearbyPairingFailed(formatUserFacingError(e, l10n: context.l10n))), backgroundColor: Colors.red),
          );
        }
      }
      return;
    }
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

  Future<void> _showQuickTextDialog() async {
    final textController = TextEditingController();
    final peers = ref.read(peersProvider);
    String? errorText;

    await showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(24)),
      ),
      builder: (ctx) {
        return StatefulBuilder(
          builder: (ctx, setSheetState) {
            final currentText = textController.text;
            final byteLen = QuickTextHelper.utf8ByteLength(currentText);
            final overLimit = byteLen > QuickTextHelper.maxBytes;

            Future<void> sendToPeer(FfiPeerInfo peer) async {
              final trimmed = textController.text.trim();
              if (trimmed.isEmpty) {
                setSheetState(() => errorText = 'Enter or paste text to send.');
                return;
              }
              final encodedLen = QuickTextHelper.utf8ByteLength(trimmed);
              if (encodedLen > QuickTextHelper.maxBytes) {
                setSheetState(() => errorText = 'Text exceeds 1 MB limit.');
                return;
              }
              try {
                final bytes = Uint8List.fromList(utf8.encode(trimmed));
                final filename = QuickTextHelper.buildTieredTextFilename(DateTime.now(), bytes.length);
                final session = ref.read(engineServiceProvider).sendMemoryBlob(
                  targetAddrs: peer.addresses,
                  name: filename,
                  bytes: bytes,
                  isClipboard: true,
                );
                if (ctx.mounted) Navigator.of(ctx).pop();
                if (mounted) {
                  ScaffoldMessenger.of(context).showSnackBar(
                    SnackBar(
                      content: Text(context.l10n.nearbySendingTextToPeer(peer.displayName, session)),
                    ),
                  );
                }
              } catch (e) {
                setSheetState(() => errorText = 'Failed to send text: $e');
              }
            }

            Future<void> stageForLater() async {
              final trimmed = textController.text.trim();
              if (trimmed.isEmpty) {
                setSheetState(() => errorText = 'Enter or paste text first.');
                return;
              }
              if (QuickTextHelper.utf8ByteLength(trimmed) > QuickTextHelper.maxBytes) {
                setSheetState(() => errorText = 'Text exceeds 1 MB limit.');
                return;
              }
              replacePendingShare(
                ref,
                PendingSharePayload(sharedText: trimmed),
              );
              if (ctx.mounted) Navigator.of(ctx).pop();
            }

            return SafeArea(
              child: Padding(
                padding: EdgeInsets.fromLTRB(
                  20,
                  18,
                  20,
                  20 + MediaQuery.of(ctx).viewInsets.bottom,
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        const Icon(Icons.text_fields_rounded),
                        const SizedBox(width: 8),
                        Text(
                          ctx.l10n.nearbyQuickTextTitle,
                          style: Theme.of(ctx)
                              .textTheme
                              .titleMedium
                              ?.copyWith(fontWeight: FontWeight.bold),
                        ),
                        const Spacer(),
                        TextButton.icon(
                          icon: const Icon(Icons.content_paste_rounded, size: 16),
                          label: Text(ctx.l10n.nearbyPasteAction),
                          onPressed: () async {
                            final rich = await PeerBoltPlatformChannel.readRichClipboard();
                            if (rich.kind == RichClipboardKind.image ||
                                rich.kind == RichClipboardKind.files) {
                              final staged = rich.toPendingSharePayload();
                              if (staged != null && ctx.mounted) {
                                replacePendingShare(ref, staged);
                                Navigator.of(ctx).pop();
                                if (mounted) {
                                  ScaffoldMessenger.of(context).showSnackBar(
                                    SnackBar(content: Text(context.l10n.nearbyStagedFromClipboard(staged.summaryLabel))),
                                  );
                                }
                              }
                              return;
                            }
                            final clip = rich.text;
                            if (clip != null && clip.isNotEmpty) {
                              setSheetState(() {
                                textController.text = clip;
                                errorText = null;
                              });
                            } else {
                              setSheetState(() => errorText = 'Clipboard is empty.');
                            }
                          },
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    TextField(
                      controller: textController,
                      minLines: 3,
                      maxLines: 6,
                      autofocus: true,
                      onChanged: (_) => setSheetState(() => errorText = null),
                      decoration: InputDecoration(
                        hintText: ctx.l10n.nearbyQuickTextHint,
                        border: const OutlineInputBorder(),
                        errorText: errorText,
                        helperText: overLimit
                            ? 'Too large (${formatNotificationBytes(byteLen, unit: ref.read(appSettingsProvider).speedUnit)} / ${formatNotificationBytes(QuickTextHelper.maxBytes, unit: ref.read(appSettingsProvider).speedUnit)} max)'
                            : (byteLen > QuickTextHelper.inlineAutoPopupMaxBytes
                                ? 'Long text file (${formatNotificationBytes(byteLen, unit: ref.read(appSettingsProvider).speedUnit)} / ${formatNotificationBytes(QuickTextHelper.maxBytes, unit: ref.read(appSettingsProvider).speedUnit)} — saves to Downloads)'
                                : 'Instant popup note (${formatNotificationBytes(byteLen, unit: ref.read(appSettingsProvider).speedUnit)} / ${formatNotificationBytes(QuickTextHelper.inlineAutoPopupMaxBytes, unit: ref.read(appSettingsProvider).speedUnit)})'),
                      ),
                    ),
                    const SizedBox(height: 12),
                    if (peers.isNotEmpty) ...[
                      Text(
                        ctx.l10n.nearbyTapDeviceToSend,
                        style: const TextStyle(fontSize: 12, color: Colors.grey),
                      ),
                      const SizedBox(height: 6),
                      Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        children: peers
                            .map(
                              (peer) => ActionChip(
                                avatar: Icon(
                                  peer.deviceClass == 'phone'
                                      ? Icons.phone_android
                                      : Icons.computer,
                                  size: 16,
                                ),
                                label: Text(peer.displayName),
                                onPressed: overLimit ? null : () => sendToPeer(peer),
                              ),
                            )
                            .toList(),
                      ),
                      const SizedBox(height: 8),
                    ],
                    Row(
                      mainAxisAlignment: MainAxisAlignment.end,
                      children: [
                        TextButton(
                          onPressed: () => Navigator.of(ctx).pop(),
                          child: Text(ctx.l10n.actionCancel),
                        ),
                        const SizedBox(width: 8),
                        FilledButton.icon(
                          icon: const Icon(Icons.ios_share, size: 16),
                          label: Text(peers.isEmpty ? 'Stage to Send' : 'Stage / Send by Code'),
                          onPressed: overLimit ? null : stageForLater,
                        ),
                      ],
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

  Widget _buildVisibilityPill(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final pb = context.pbColors;
    final isOff = _visibility == FfiVisibilityMode.hidden;
    final isEveryone = _visibility == FfiVisibilityMode.everyone;
    final color = isOff
        ? cs.onSurfaceVariant
        : (isEveryone ? pb.success : cs.primary);
    final icon = isOff
        ? Icons.visibility_off_rounded
        : (isEveryone ? Icons.public_rounded : Icons.verified_user_rounded);
    final label = isOff
        ? 'Off'
        : (isEveryone
            ? (_visibilitySecondsRemaining > 0
                ? 'Everyone ${_visibilitySecondsRemaining ~/ 60}:${(_visibilitySecondsRemaining % 60).toString().padLeft(2, '0')}'
                : 'Everyone')
            : 'Trusted');

    return Padding(
      padding: const EdgeInsets.only(right: 4),
      child: Tooltip(
        message: isOff ? 'Tap to turn visibility back on' : 'Tap to hide immediately on shared Wi-Fi',
        child: ActionChip(
          visualDensity: VisualDensity.compact,
          avatar: Icon(icon, size: 15, color: color),
          label: Text(
            label,
            style: TextStyle(
              fontSize: 12,
              fontWeight: FontWeight.w600,
              color: color,
              fontFeatures: const [FontFeature.tabularFigures()],
            ),
          ),
          side: BorderSide(color: color.withValues(alpha: 0.35)),
          backgroundColor: color.withValues(alpha: 0.11),
          onPressed: () {
            if (isOff) {
              _setVisibility(_lastVisibleMode);
            } else {
              _setVisibility(FfiVisibilityMode.hidden);
            }
          },
        ),
      ),
    );
  }

  Future<void> _showManualConnectDialog() async {
    final controller = TextEditingController();
    final engine = ref.read(engineServiceProvider);
    final localIps = await _resolveLocalIpv4Cidrs(engine);
    if (!mounted) return;
    String? errorText;
    bool probing = false;
    FfiPeerProbeResult? probeResult;
    ConnectionDiagnosis? diagnosis;

    showDialog(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setDialogState) {
          PairingCodeResult? parseOrSetError() {
            final resolved = PairingCode.resolveInput(
              controller.text,
              localIpv4Addrs: localIps,
            );
            if (resolved == null) {
              final trimmed = controller.text.trim();
              setDialogState(() {
                probeResult = null;
                if (trimmed.startsWith('127.')) {
                  errorText = 'Loopback 127.0.0.1 is this device itself — use the peer\'s LAN IP or PB- code.';
                } else if (localIps.isEmpty && PairingCode.decodeSixDigitPin(trimmed) != null) {
                  errorText = 'No local Wi-Fi/LAN detected for 6-digit PIN — connect to Wi-Fi or enter PB- code / ip:port.';
                } else {
                  errorText = 'Enter a valid 6-digit PIN (e.g. 084-073), PB- code, or LAN ip:port.';
                }
              });
            }
            return resolved;
          }

          Future<void> runProbe() async {
            final resolved = parseOrSetError();
            if (resolved == null) return;
            var probeAddrs = resolved.targetAddrs;
            if (probeAddrs.isEmpty && resolved.qrUri != null) {
              final qp = Uri.tryParse(resolved.qrUri!)?.queryParameters;
              final ip = qp?['ip']?.trim();
              final port = qp?['port']?.trim() ?? qp?['p']?.trim() ?? '${PairingCode.basePort}';
              if (ip != null && ip.isNotEmpty) {
                probeAddrs = [ip.contains(':') ? '[$ip]:$port' : '$ip:$port'];
              }
            }
            if (probeAddrs.isEmpty) {
              setDialogState(() {
                errorText = 'No reachable IP/port found in input.';
              });
              return;
            }
            final knownPeers = ref.read(peersProvider);
            final targetHost = extractHostFromEndpoint(probeAddrs.first);
            final discoveredViaLan = knownPeers.any(
              (p) => p.addresses.any((a) => extractHostFromEndpoint(a) == targetHost),
            );
            setDialogState(() {
              probing = true;
              errorText = null;
              probeResult = null;
              diagnosis = null;
            });
            try {
              final res = await engine.probePeer(targetAddrs: probeAddrs);
              if (!ctx.mounted) return;
              setDialogState(() {
                probing = false;
                probeResult = res;
                diagnosis = diagnosePeerConnection(
                  localCidrs: localIps,
                  targetEndpoint: probeAddrs.first,
                  discoveredViaLan: discoveredViaLan,
                  probeResult: res,
                );
              });
            } catch (e) {
              if (!ctx.mounted) return;
              final errMsg = e.toString().replaceFirst('Exception: ', '');
              setDialogState(() {
                probing = false;
                errorText = 'Unreachable: $errMsg';
                diagnosis = diagnosePeerConnection(
                  localCidrs: localIps,
                  targetEndpoint: probeAddrs.first,
                  discoveredViaLan: discoveredViaLan,
                  probeError: errMsg,
                );
              });
            }
          }

          Future<void> submit({required String mode}) async {
            final resolved = parseOrSetError();
            if (resolved == null) return;
            Navigator.pop(ctx);
            if (mode == 'pair') {
              if (mounted) {
                ScaffoldMessenger.of(context).showSnackBar(
                  SnackBar(content: Text(context.l10n.nearbyConnectingForPairing)),
                );
              }
              try {
                final session = await engine.pairPeer(
                  targetAddrs: resolved.qrUri != null ? const [] : resolved.targetAddrs,
                  qrUri: resolved.qrUri,
                );
                if (mounted) {
                  ScaffoldMessenger.of(context).showSnackBar(
                    SnackBar(content: Text(context.l10n.nearbyStartingPairingSession(session))),
                  );
                }
              } catch (e) {
                if (mounted) {
                  ScaffoldMessenger.of(context).showSnackBar(
                    SnackBar(content: Text(context.l10n.nearbyPairingFailed(formatUserFacingError(e, l10n: context.l10n))), backgroundColor: Colors.red),
                  );
                }
              }
              return;
            }
            final folder = mode == 'folder';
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
            title: Text(ctx.l10n.nearbyConnectByCodeTitle),
            content: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                TextField(
                  controller: controller,
                  autofocus: true,
                  decoration: InputDecoration(
                    labelText: ctx.l10n.nearbyCodeOrIpLabel,
                    hintText: ctx.l10n.nearbyCodeOrIpHint,
                    errorText: errorText,
                  ),
                  keyboardType: TextInputType.url,
                  onChanged: (_) {
                    if (errorText != null || probeResult != null || diagnosis != null) {
                      setDialogState(() {
                        errorText = null;
                        probeResult = null;
                        diagnosis = null;
                      });
                    }
                  },
                ),
                const SizedBox(height: 8),
                Row(
                  children: [
                    OutlinedButton.icon(
                      onPressed: probing ? null : runProbe,
                      icon: probing
                          ? const SizedBox(
                              width: 14,
                              height: 14,
                              child: CircularProgressIndicator(strokeWidth: 2),
                            )
                          : const Icon(Icons.network_check_rounded, size: 16),
                      label: Text(probing ? 'Probing...' : 'Test Connection'),
                    ),
                  ],
                ),
                if (diagnosis != null &&
                    (probeResult == null ||
                        diagnosis!.code == ConnectionDiagnosisCode.multicastBlocked)) ...[
                  const SizedBox(height: 8),
                  Container(
                    width: double.infinity,
                    padding: const EdgeInsets.all(10),
                    decoration: BoxDecoration(
                      color: diagnosis!.isHealthy
                          ? Colors.blue.shade50
                          : Colors.amber.shade50,
                      borderRadius: BorderRadius.circular(10),
                      border: Border.all(
                        color: diagnosis!.isHealthy
                            ? Colors.blue.shade200
                            : Colors.amber.shade300,
                      ),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          diagnosis!.title,
                          style: TextStyle(
                            fontWeight: FontWeight.bold,
                            fontSize: 12,
                            color: diagnosis!.isHealthy
                                ? Colors.blue.shade900
                                : Colors.amber.shade900,
                          ),
                        ),
                        const SizedBox(height: 3),
                        Text(diagnosis!.summary, style: const TextStyle(fontSize: 11.5)),
                        const SizedBox(height: 4),
                        Text(
                          ctx.l10n.nearbyFixHint(diagnosis!.actionHint),
                          style: TextStyle(
                            fontSize: 11.5,
                            fontWeight: FontWeight.w600,
                            color: diagnosis!.isHealthy
                                ? Colors.blue.shade900
                                : Colors.amber.shade900,
                          ),
                        ),
                        if (diagnosis!.localSubnets.isNotEmpty) ...[
                          const SizedBox(height: 4),
                          Text(
                            ctx.l10n.nearbyLocalTargetSubnets(
                              diagnosis!.localSubnets.join(', '),
                              diagnosis!.targetEndpoint,
                            ),
                            style: const TextStyle(
                              fontSize: 10.5,
                              fontFamily: 'monospace',
                              color: Colors.black54,
                            ),
                          ),
                        ],
                      ],
                    ),
                  ),
                ],
                if (probeResult != null) ...[
                  const SizedBox(height: 8),
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                    decoration: BoxDecoration(
                      color: Colors.green.withValues(alpha: 0.12),
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: Row(
                      children: [
                        const Icon(Icons.check_circle_outline, color: Colors.green, size: 18),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            '${probeResult!.displayName ?? (probeResult!.visibilityRestricted ? ctx.l10n.nearbyTrustedOnlyDevice : ctx.l10n.nearbyReachablePeerFallback)} '
                            '(${probeResult!.rttMs} ms · ${probeResult!.trustLevel.name})',
                            style: const TextStyle(fontSize: 12),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
                const SizedBox(height: 8),
                Text(
                  ctx.l10n.nearbyManualConnectTip,
                  style: const TextStyle(fontSize: 11, color: Colors.grey),
                ),
              ],
            ),
            actions: [
              TextButton(onPressed: () => Navigator.pop(ctx), child: Text(ctx.l10n.actionCancel)),
              TextButton.icon(
                icon: const Icon(Icons.verified_user_outlined, size: 18),
                label: Text(ctx.l10n.nearbyPairAction),
                onPressed: () => submit(mode: 'pair'),
              ),
              TextButton.icon(
                icon: const Icon(Icons.drive_folder_upload_outlined, size: 18),
                label: Text(ctx.l10n.nearbyFolderAction),
                onPressed: () => submit(mode: 'folder'),
              ),
              ElevatedButton(
                onPressed: () => submit(mode: 'files'),
                child: Text(ctx.l10n.nearbySendFilesAction),
              ),
            ],
          );
        },
      ),
    );
  }

  Future<void> _sendStagedPayload({
    required PendingSharePayload pending,
    required List<String> targetAddrs,
    String? qrUri,
  }) async {
    final engine = ref.read(engineServiceProvider);
    try {
      int? lastSession;
      if (pending.paths.isNotEmpty || pending.fdRefs.isNotEmpty) {
        final fdItems = pending.fdRefs.isNotEmpty
            ? await PeerBoltPlatformChannel.detachStagedFds(pending.fdTokens)
            : const <FfiFdSourceItem>[];
        // Clear pending state right after detaching so tokens cannot be reused
        ref.read(pendingShareProvider.notifier).state = null;
        lastSession = engine.sendFiles(
          targetAddrs: targetAddrs,
          paths: pending.paths,
          fdItems: fdItems,
          qrUri: qrUri,
        );
      } else if (pending.memoryBlobs.isNotEmpty) {
        ref.read(pendingShareProvider.notifier).state = null;
        for (final blob in pending.memoryBlobs) {
          lastSession = engine.sendMemoryBlob(
            targetAddrs: targetAddrs,
            name: blob.name,
            bytes: blob.bytes,
            mtimeNs: blob.mtimeNs == 0 ? null : blob.mtimeNs,
            qrUri: qrUri,
            isClipboard: true,
          );
        }
      } else if (pending.hasText) {
        final trimmed = pending.sharedText!.trim();
        final bytes = Uint8List.fromList(utf8.encode(trimmed));
        final filename = QuickTextHelper.buildTieredTextFilename(DateTime.now(), bytes.length);
        ref.read(pendingShareProvider.notifier).state = null;
        lastSession = engine.sendMemoryBlob(
          targetAddrs: targetAddrs,
          name: filename,
          bytes: bytes,
          qrUri: qrUri,
          isClipboard: true,
        );
      }
      if (lastSession != null && mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.nearbyStartingTransfer(lastSession))),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.nearbyTransferInitFailed(formatUserFacingError(e, l10n: context.l10n))), backgroundColor: Colors.red),
        );
      }
    }
  }

  Future<void> _pickAndSendFiles({required List<String> targetAddrs, String? qrUri}) async {
    final pending = ref.read(pendingShareProvider);
    if (pending != null && (pending.hasFiles || pending.hasText)) {
      await _sendStagedPayload(pending: pending, targetAddrs: targetAddrs, qrUri: qrUri);
      return;
    }

    List<String> validPaths = const [];
    List<StagedFdRef> stagedFds = const [];
    if (Platform.isAndroid) {
      final picked = await PeerBoltPlatformChannel.pickFilesZeroCopyRich();
      if (picked.isEmpty) return;
      validPaths = picked.paths;
      stagedFds = picked.fdRefs;
    } else {
      final result = await FilePicker.platform.pickFiles(allowMultiple: true);
      if (result == null || result.paths.isEmpty) return;
      validPaths = result.paths.whereType<String>().toList();
    }
    if (validPaths.isEmpty && stagedFds.isEmpty) return;

    final engine = ref.read(engineServiceProvider);
    try {
      final fdItems = stagedFds.isNotEmpty
          ? await PeerBoltPlatformChannel.detachStagedFds(
              stagedFds.map((e) => e.token).toList(),
            )
          : const <FfiFdSourceItem>[];
      final session = engine.sendFiles(
        targetAddrs: targetAddrs,
        paths: validPaths,
        fdItems: fdItems,
        qrUri: qrUri,
      );
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.nearbyStartingTransfer(session))),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.nearbyTransferInitFailed(formatUserFacingError(e, l10n: context.l10n))), backgroundColor: Colors.red),
        );
      }
    }
  }

  Future<void> _pickAndSendFolder({required List<String> targetAddrs, String? qrUri}) async {
    String? pickedDir;
    if (Platform.isAndroid) {
      pickedDir = await PeerBoltPlatformChannel.pickDirectoryZeroCopy();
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
          SnackBar(content: Text(context.l10n.nearbyStartingFolderTransfer(session))),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.nearbyFolderTransferInitFailed(formatUserFacingError(e, l10n: context.l10n))), backgroundColor: Colors.red),
        );
      }
    }
  }

  Future<void> _pasteFromClipboardAndStage() async {
    final rich = await PeerBoltPlatformChannel.readRichClipboard();
    if (!mounted) return;
    if (rich.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.nearbyClipboardEmpty)),
      );
      return;
    }
    if (rich.kind == RichClipboardKind.text) {
      final len = QuickTextHelper.utf8ByteLength(rich.text!.trim());
      if (len > QuickTextHelper.maxBytes) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.nearbyClipboardTooLarge)),
        );
        return;
      }
    }
    final payload = rich.toPendingSharePayload();
    if (payload == null) return;
    replacePendingShare(ref, payload);
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(context.l10n.nearbyReadyToShareClipboard(payload.summaryLabel))),
    );
  }


  Future<void> _runLinkSpeedTest(FfiPeerInfo peer) async {
    if (peer.addresses.isEmpty) return;
    final speedUnit = ref.read(appSettingsProvider).speedUnit;

    showDialog<void>(
      context: context,
      barrierDismissible: false,
      builder: (ctx) => AlertDialog(
        title: Text(ctx.l10n.nearbyTestingLinkTitle(peer.displayName)),
        content: Row(
          children: [
            const SizedBox(
              width: 24,
              height: 24,
              child: CircularProgressIndicator(strokeWidth: 2.5),
            ),
            const SizedBox(width: 16),
            Expanded(
              child: Text(ctx.l10n.nearbyTestingLinkBody),
            ),
          ],
        ),
      ),
    );

    try {
      final res = await ref.read(engineServiceProvider).testLinkSpeed(
            targetAddrs: peer.addresses,
            durationMs: 3000,
          );
      if (!mounted) return;
      Navigator.of(context, rootNavigator: true).pop();

      final speedLabel = formatSpeedFromMBps(res.throughputMBps, speedUnit);
      final retrans = res.tcpRetransmits;
      final rttText = res.kernelRttUs != null && res.kernelRttUs! > 0
          ? '${(res.kernelRttUs! / 1000.0).toStringAsFixed(1)} ms kernel (${res.rttMs} ms handshake)'
          : '${res.rttMs} ms';
      final verdict = (retrans != null && retrans > 20)
          ? 'High TCP retransmits ($retrans) detected — Wi-Fi interference or weak signal is limiting speed.'
          : (res.throughputMBps < 20.0
              ? 'Raw link ceiling is under 20 MB/s — likely 2.4 GHz Wi-Fi or distant router.'
              : 'Healthy encrypted link — slower file transfers point to disk I/O rather than Wi-Fi.');

      await showDialog<void>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Text(ctx.l10n.nearbyLinkTestResultTitle(res.peerName ?? peer.displayName)),
          content: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                speedLabel,
                style: Theme.of(ctx).textTheme.headlineSmall?.copyWith(
                      fontWeight: FontWeight.bold,
                      color: Theme.of(ctx).colorScheme.primary,
                    ),
              ),
              const SizedBox(height: 8),
              Text(ctx.l10n.nearbyLinkEndpoint(res.resolvedAddr)),
              Text(ctx.l10n.nearbyLinkRtt(rttText)),
              Text(ctx.l10n.nearbyLinkCipher(res.cipherSuite)),
              if (retrans != null) Text(ctx.l10n.nearbyLinkRetransmits(retrans)),
              if (res.sndCwnd != null) Text(ctx.l10n.nearbyLinkCwnd(res.sndCwnd!)),
              const SizedBox(height: 10),
              Text(
                verdict,
                style: Theme.of(ctx).textTheme.bodySmall?.copyWith(
                      color: Theme.of(ctx).colorScheme.onSurfaceVariant,
                    ),
              ),
            ],
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(ctx).pop(),
              child: Text(ctx.l10n.actionClose),
            ),
          ],
        ),
      );
    } catch (e) {
      if (!mounted) return;
      Navigator.of(context, rootNavigator: true).pop();
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(context.l10n.nearbyLinkTestFailed(formatUserFacingError(e, l10n: context.l10n))),
          backgroundColor: Colors.red,
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final rawPeers = ref.watch(peersProvider);
    final history = ref.watch(transferHistoryProvider);
    final peers = sortPeersByPriority(
      rawPeers,
      recencyIndex: buildPeerRecencyIndex(history),
    );
    final pendingShare = ref.watch(pendingShareProvider);
    final mutedPeers = ref.watch(mutedOfferPeersProvider);
    final isDesktop = Platform.isLinux || Platform.isWindows || Platform.isMacOS;

    final l10n = context.l10n;
    final compactAppBar = MediaQuery.sizeOf(context).width < 480;

    final scaffold = Scaffold(
      appBar: AppBar(
        title: Text(l10n.navNearby),
        actions: [
          _buildVisibilityPill(context),
          if (!compactAppBar) ...[
            IconButton(
              icon: const Icon(Icons.content_paste_go_rounded),
              tooltip: isDesktop
                  ? '${l10n.actionPasteClipboard} (Ctrl+V / Cmd+V)'
                  : l10n.actionPasteClipboard,
              onPressed: _pasteFromClipboardAndStage,
            ),
            IconButton(
              icon: const Icon(Icons.text_fields_rounded),
              tooltip: l10n.actionQuickText,
              onPressed: _showQuickTextDialog,
            ),
            if (Platform.isAndroid)
              IconButton(
                icon: const Icon(Icons.qr_code_scanner),
                tooltip: l10n.actionScanPairingQr,
                onPressed: _openQrScanner,
              ),
            IconButton(
              icon: const Icon(Icons.qr_code_2),
              tooltip: l10n.actionShowPairingQr,
              onPressed: _showQrModal,
            ),
            IconButton(
              icon: const Icon(Icons.add_link),
              tooltip: l10n.actionConnectToIp,
              onPressed: _showManualConnectDialog,
            ),
          ] else ...[
            if (Platform.isAndroid)
              IconButton(
                icon: const Icon(Icons.qr_code_scanner),
                tooltip: l10n.actionScanPairingQr,
                onPressed: _openQrScanner,
              ),
            PopupMenuButton<String>(
              tooltip: l10n.actionMoreActions,
              onSelected: (action) {
                switch (action) {
                  case 'paste':
                    unawaited(_pasteFromClipboardAndStage());
                  case 'quick_text':
                    _showQuickTextDialog();
                  case 'show_qr':
                    _showQrModal();
                  case 'connect_ip':
                    _showManualConnectDialog();
                }
              },
              itemBuilder: (_) => [
                PopupMenuItem(
                  value: 'paste',
                  child: ListTile(
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    leading: const Icon(Icons.content_paste_go_rounded),
                    title: Text(l10n.actionPasteClipboard),
                  ),
                ),
                PopupMenuItem(
                  value: 'quick_text',
                  child: ListTile(
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    leading: const Icon(Icons.text_fields_rounded),
                    title: Text(l10n.actionQuickText),
                  ),
                ),
                PopupMenuItem(
                  value: 'show_qr',
                  child: ListTile(
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    leading: const Icon(Icons.qr_code_2),
                    title: Text(l10n.actionShowPairingQr),
                  ),
                ),
                PopupMenuItem(
                  value: 'connect_ip',
                  child: ListTile(
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    leading: const Icon(Icons.add_link),
                    title: Text(l10n.actionConnectToIp),
                  ),
                ),
              ],
            ),
          ],
        ],
      ),
      body: Column(
        children: [
          if (Platform.isWindows &&
              !_dismissedFirewallBanner &&
              (_windowsFirewallStatus == WindowsFirewallStatus.missing ||
                  _windowsFirewallStatus == WindowsFirewallStatus.blocked))
            Card(
              margin: EdgeInsets.fromLTRB(
                pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
                12,
                pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
                0,
              ),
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
                                ? 'Windows Defender Firewall is blocking ${BrandConfig.appName} ports'
                                : 'Windows Defender Firewall rules missing for ${BrandConfig.appName}',
                            style: TextStyle(
                              fontWeight: FontWeight.bold,
                              color: Theme.of(context).colorScheme.onErrorContainer,
                            ),
                          ),
                        ),
                        IconButton(
                          icon: const Icon(Icons.close, size: 18),
                          tooltip: context.l10n.actionDismiss,
                          visualDensity: VisualDensity.compact,
                          onPressed: () => setState(() => _dismissedFirewallBanner = true),
                        ),
                      ],
                    ),
                    const SizedBox(height: 4),
                    Text(
                      context.l10n.nearbyWinFirewallBody,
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
                          label: Text(context.l10n.nearbyAllowPorts),
                        ),
                        OutlinedButton.icon(
                          onPressed: () {
                            Clipboard.setData(
                              const ClipboardData(
                                text: WindowsFirewallHelper.manualNetshCommand,
                              ),
                            );
                            ScaffoldMessenger.of(context).showSnackBar(
                              SnackBar(
                                content: Text(context.l10n.nearbyCopiedNetsh),
                              ),
                            );
                          },
                          icon: const Icon(Icons.copy, size: 16),
                          label: Text(context.l10n.nearbyCopyNetshCommand),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          // Staged Share Sheet / Deep-Link Banner (#30)
          if (pendingShare != null && !pendingShare.isEmpty)
            Card(
              margin: EdgeInsets.fromLTRB(
                pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
                12,
                pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
                0,
              ),
              color: Theme.of(context).colorScheme.primaryContainer,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                child: Row(
                  children: [
                    if (pendingShare.memoryBlobs.length == 1 &&
                        pendingShare.memoryBlobs.first.bytes.isNotEmpty)
                      ClipRRect(
                        borderRadius: BorderRadius.circular(8),
                        child: Image.memory(
                          pendingShare.memoryBlobs.first.bytes,
                          width: 40,
                          height: 40,
                          fit: BoxFit.cover,
                          errorBuilder: (_, __, ___) => Icon(
                            Icons.image_rounded,
                            color: Theme.of(context).colorScheme.onPrimaryContainer,
                          ),
                        ),
                      )
                    else
                      Icon(
                        pendingShare.hasQrUri
                            ? Icons.qr_code_2
                            : (pendingShare.hasFiles
                                ? Icons.ios_share
                                : Icons.text_snippet_outlined),
                        color: Theme.of(context).colorScheme.onPrimaryContainer,
                      ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            pendingShare.hasQrUri
                                ? 'Pairing Link Received'
                                : 'Ready to Share — Tap a Device Below',
                            style: TextStyle(
                              fontWeight: FontWeight.bold,
                              fontSize: 13,
                              color: Theme.of(context).colorScheme.onPrimaryContainer,
                            ),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            pendingShare.summaryLabel,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 12,
                              color: Theme.of(context).colorScheme.onPrimaryContainer,
                            ),
                          ),
                        ],
                      ),
                    ),
                    if (pendingShare.hasQrUri)
                      FilledButton(
                        onPressed: () {
                          final qr = pendingShare.qrUri!;
                          replacePendingShare(ref, null);
                          _pickAndSendFiles(targetAddrs: const [], qrUri: qr);
                        },
                        child: Text(context.l10n.actionSend),
                      )
                    else
                      TextButton(
                        onPressed: _showManualConnectDialog,
                        child: Text(context.l10n.nearbyByCodeAction),
                      ),
                    IconButton(
                      icon: const Icon(Icons.close, size: 18),
                      tooltip: context.l10n.nearbyClearStagedItems,
                      onPressed: () => replacePendingShare(ref, null),
                    ),
                  ],
                ),
              ),
            ),
          // One-tap Visibility Strip (#33)
          Padding(
            padding: EdgeInsets.fromLTRB(
              pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
              8,
              pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
              6,
            ),
            child: SizedBox(
              width: double.infinity,
              child: SegmentedButton<FfiVisibilityMode>(
                showSelectedIcon: false,
                style: const ButtonStyle(
                  visualDensity: VisualDensity.compact,
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
                segments: [
                  ButtonSegment(
                    value: FfiVisibilityMode.everyone,
                    icon: const Icon(Icons.public_rounded, size: 16),
                    label: Text(context.l10n.visibilityEveryone),
                  ),
                  ButtonSegment(
                    value: FfiVisibilityMode.contacts,
                    icon: const Icon(Icons.verified_user_rounded, size: 16),
                    label: Text(context.l10n.visibilityTrustedOnly),
                  ),
                  ButtonSegment(
                    value: FfiVisibilityMode.hidden,
                    icon: const Icon(Icons.visibility_off_rounded, size: 16),
                    label: Text(context.l10n.visibilityOff),
                  ),
                ],
                selected: {_visibility},
                onSelectionChanged: (selection) {
                  if (selection.isNotEmpty) {
                    _setVisibility(selection.first);
                  }
                },
              ),
            ),
          ),

          if (_visibility == FfiVisibilityMode.hidden)
            Padding(
              padding: EdgeInsets.fromLTRB(
                pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
                4,
                pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
                0,
              ),
              child: Material(
                color: Theme.of(context)
                    .colorScheme
                    .surfaceContainerHighest
                    .withValues(alpha: 0.6),
                borderRadius: BorderRadius.circular(10),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 7),
                  child: Row(
                    children: [
                      Icon(
                        Icons.visibility_off_rounded,
                        size: 15,
                        color: Theme.of(context).colorScheme.onSurfaceVariant,
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          context.l10n.nearbyHiddenBanner,
                          style: TextStyle(
                            fontSize: 11.5,
                            color: Theme.of(context).colorScheme.onSurfaceVariant,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),

          if (mutedPeers.isNotEmpty)
            Padding(
              padding: EdgeInsets.fromLTRB(
                pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
                4,
                pbResponsiveHorizontalPadding(context, maxContentWidth: 1080, minPadding: 14),
                0,
              ),
              child: Material(
                color: Theme.of(context).colorScheme.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(10),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
                  child: Row(
                    children: [
                      const Icon(Icons.notifications_off_outlined, size: 16),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          context.l10n.nearbyMutedSendersCount(mutedPeers.length),
                          style: const TextStyle(fontSize: 12),
                        ),
                      ),
                      TextButton(
                        onPressed: () {
                          ref.read(mutedOfferPeersProvider.notifier).state =
                              const <String>{};
                        },
                        child: Text(context.l10n.nearbyUnmuteAll),
                      ),
                    ],
                  ),
                ),
              ),
            ),

          // Peers List
          Expanded(
            child: peers.isEmpty
                ? Center(
                    child: SingleChildScrollView(
                      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 20),
                      child: Column(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          SizedBox(
                            width: 84,
                            height: 84,
                            child: Stack(
                              alignment: Alignment.center,
                              children: [
                                Container(
                                  width: 84,
                                  height: 84,
                                  decoration: BoxDecoration(
                                    shape: BoxShape.circle,
                                    color: Theme.of(context)
                                        .colorScheme
                                        .primary
                                        .withValues(alpha: 0.08),
                                  ),
                                ),
                                Container(
                                  width: 58,
                                  height: 58,
                                  decoration: BoxDecoration(
                                    shape: BoxShape.circle,
                                    color: Theme.of(context).colorScheme.primaryContainer,
                                  ),
                                  child: Icon(
                                    Icons.radar_rounded,
                                    size: 28,
                                    color: Theme.of(context).colorScheme.primary,
                                  ),
                                ),
                                SizedBox(
                                  width: 72,
                                  height: 72,
                                  child: CircularProgressIndicator(
                                    strokeWidth: 2.2,
                                    color: Theme.of(context)
                                        .colorScheme
                                        .primary
                                        .withValues(alpha: 0.55),
                                  ),
                                ),
                              ],
                            ),
                          ),
                          const SizedBox(height: 16),
                          Text(
                            context.l10n.nearbyLookingForDevices,
                            style: Theme.of(context).textTheme.titleMedium?.copyWith(
                                  fontWeight: FontWeight.w700,
                                ),
                          ),
                          const SizedBox(height: 14),
                          ConstrainedBox(
                            constraints: const BoxConstraints(maxWidth: 460),
                            child: Card(
                              elevation: 0,
                              shape: RoundedRectangleBorder(
                                borderRadius: BorderRadius.circular(14),
                                side: BorderSide(
                                  color: Theme.of(context).colorScheme.outlineVariant,
                                ),
                              ),
                              child: Padding(
                                padding: const EdgeInsets.all(14),
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Row(
                                      children: [
                                        const Icon(Icons.help_outline_rounded, size: 18),
                                        const SizedBox(width: 8),
                                        Text(
                                          context.l10n.nearbyNotSeeingDeviceTitle,
                                          style: const TextStyle(
                                            fontWeight: FontWeight.bold,
                                            fontSize: 13,
                                          ),
                                        ),
                                      ],
                                    ),
                                    const SizedBox(height: 8),
                                    Text(
                                      context.l10n.nearbyNotSeeingDeviceTips,
                                      style: const TextStyle(fontSize: 12, height: 1.45),
                                    ),
                                    const SizedBox(height: 10),
                                    Wrap(
                                      spacing: 8,
                                      runSpacing: 8,
                                      children: [
                                        FilledButton.tonalIcon(
                                          icon: const Icon(Icons.qr_code_2, size: 16),
                                          label: Text(context.l10n.nearbyShowQrCode),
                                          onPressed: _showQrModal,
                                        ),
                                        if (Platform.isAndroid)
                                          FilledButton.tonalIcon(
                                            icon: const Icon(Icons.qr_code_scanner, size: 16),
                                            label: Text(context.l10n.nearbyScanQr),
                                            onPressed: _openQrScanner,
                                          ),
                                        OutlinedButton.icon(
                                          icon: const Icon(Icons.add_link, size: 16),
                                          label: Text(context.l10n.actionConnectToIp),
                                          onPressed: _showManualConnectDialog,
                                        ),
                                      ],
                                    ),
                                  ],
                                ),
                              ),
                            ),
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
                                                context.l10n.nearbyLinuxFirewallBlocking(hint.toolName),
                                                style: const TextStyle(
                                                  fontSize: 12,
                                                  fontWeight: FontWeight.bold,
                                                ),
                                              ),
                                            ),
                                            IconButton(
                                              icon: const Icon(Icons.copy, size: 16),
                                              tooltip: context.l10n.nearbyCopyFirewallCommand,
                                              visualDensity: VisualDensity.compact,
                                              onPressed: () {
                                                Clipboard.setData(
                                                  ClipboardData(text: hint.command),
                                                );
                                                ScaffoldMessenger.of(ctx).showSnackBar(
                                                  SnackBar(
                                                    content: Text(ctx.l10n.nearbyFirewallCommandCopied),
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
                    ),
                  )
                : LayoutBuilder(
                    builder: (listCtx, listConstraints) {
                      final hPad = pbResponsiveHorizontalPadding(
                        listCtx,
                        maxContentWidth: 1080,
                        minPadding: 14,
                        availableWidth: listConstraints.maxWidth,
                      );
                      final contentWidth = listConstraints.maxWidth - (hPad * 2);
                      final useTwoColumns = contentWidth >= 740 &&
                          MediaQuery.textScalerOf(listCtx).scale(14) < 20;
                      final cs = Theme.of(listCtx).colorScheme;
                      final pb = listCtx.pbColors;

                      Widget buildPeerCard(FfiPeerInfo peer) {
                        final shortPeerId = PeerBoltEngineService.formatShortPeerId(peer.peerIdHex);
                        final hasDuplicateName = peers
                                .where((p) => p.displayName.toLowerCase() == peer.displayName.toLowerCase())
                                .length >
                            1;
                        final hasStagedShare = pendingShare != null &&
                            (pendingShare.hasFiles || pendingShare.hasText);
                        final peerSemanticLabel =
                            '${peer.displayName}, ${peer.isTrusted ? l10n.peerTrustedBadge : l10n.peerNearbyLabel}, '
                            '${peer.linkClass}${peer.addresses.isNotEmpty ? ", ${peer.addresses.first}" : ""}';
                        final isPhone = peer.deviceClass == 'phone';

                        final actionButtons = <Widget>[
                          if (!peer.isTrusted)
                            IconButton.outlined(
                              icon: const Icon(Icons.verified_user_outlined, size: 18),
                              tooltip: l10n.actionPairDevice,
                              visualDensity: VisualDensity.compact,
                              onPressed: peer.addresses.isEmpty
                                  ? null
                                  : () async {
                                      try {
                                        final session = await ref
                                            .read(engineServiceProvider)
                                            .pairPeer(targetAddrs: peer.addresses);
                                        if (!context.mounted) return;
                                        ScaffoldMessenger.of(context).showSnackBar(
                                          SnackBar(
                                            content: Text(
                                              context.l10n.nearbyPairingWithPeer(peer.displayName, session),
                                            ),
                                          ),
                                        );
                                      } catch (e) {
                                        if (!context.mounted) return;
                                        ScaffoldMessenger.of(context).showSnackBar(
                                          SnackBar(
                                            content: Text(
                                              context.l10n.nearbyPairingFailed(
                                                formatUserFacingError(e, l10n: context.l10n),
                                              ),
                                            ),
                                            backgroundColor: Colors.red,
                                          ),
                                        );
                                      }
                                    },
                            ),
                          IconButton.outlined(
                            icon: const Icon(Icons.speed_outlined, size: 18),
                            tooltip: l10n.actionTestLinkSpeed,
                            visualDensity: VisualDensity.compact,
                            onPressed: peer.addresses.isEmpty
                                ? null
                                : () => _runLinkSpeedTest(peer),
                          ),
                          IconButton.outlined(
                            icon: const Icon(Icons.drive_folder_upload_outlined, size: 18),
                            tooltip: l10n.actionSendFolder,
                            visualDensity: VisualDensity.compact,
                            onPressed: () => _pickAndSendFolder(targetAddrs: peer.addresses),
                          ),
                          FilledButton.icon(
                            icon: const Icon(Icons.send_rounded, size: 16),
                            label: Text(l10n.actionSend),
                            onPressed: () => _pickAndSendFiles(targetAddrs: peer.addresses),
                          ),
                        ];

                        final avatar = ExcludeSemantics(
                          child: Stack(
                            clipBehavior: Clip.none,
                            children: [
                              Container(
                                width: 46,
                                height: 46,
                                decoration: BoxDecoration(
                                  color: peer.isTrusted
                                      ? cs.primaryContainer
                                      : cs.surfaceContainerHigh,
                                  borderRadius: BorderRadius.circular(13),
                                ),
                                child: Icon(
                                  isPhone ? Icons.smartphone_rounded : Icons.laptop_mac_rounded,
                                  size: 23,
                                  color: peer.isTrusted ? cs.primary : cs.onSurfaceVariant,
                                ),
                              ),
                              Positioned(
                                right: -2,
                                bottom: -2,
                                child: Container(
                                  width: 12,
                                  height: 12,
                                  decoration: BoxDecoration(
                                    color: pb.success,
                                    shape: BoxShape.circle,
                                    border: Border.all(color: pb.cardSurface, width: 2),
                                  ),
                                ),
                              ),
                            ],
                          ),
                        );

                        final peerDetails = Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Wrap(
                                spacing: 6,
                                runSpacing: 4,
                                crossAxisAlignment: WrapCrossAlignment.center,
                                children: [
                                  Text(
                                    peer.displayName,
                                    style: Theme.of(listCtx).textTheme.titleSmall?.copyWith(
                                          fontWeight: FontWeight.w700,
                                          fontSize: 15,
                                        ),
                                    overflow: TextOverflow.ellipsis,
                                  ),
                                  if (hasDuplicateName && shortPeerId.isNotEmpty)
                                    Container(
                                      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1.5),
                                      decoration: BoxDecoration(
                                        color: cs.surfaceContainerHigh,
                                        borderRadius: BorderRadius.circular(6),
                                      ),
                                      child: Text(
                                        '#$shortPeerId',
                                        style: TextStyle(
                                          fontFamily: 'monospace',
                                          fontSize: 10,
                                          fontWeight: FontWeight.w700,
                                          color: cs.onSurfaceVariant,
                                        ),
                                      ),
                                    ),
                                  if (peer.isTrusted)
                                    Container(
                                      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
                                      decoration: BoxDecoration(
                                        color: pb.successSoft,
                                        borderRadius: BorderRadius.circular(7),
                                      ),
                                      child: Row(
                                        mainAxisSize: MainAxisSize.min,
                                        children: [
                                          Icon(Icons.verified_user_rounded, size: 11, color: pb.success),
                                          const SizedBox(width: 3),
                                          Text(
                                            l10n.peerTrustedBadge,
                                            style: TextStyle(
                                              fontSize: 10.5,
                                              fontWeight: FontWeight.w700,
                                              color: pb.success,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                ],
                              ),
                              const SizedBox(height: 6),
                              Wrap(
                                spacing: 8,
                                runSpacing: 5,
                                crossAxisAlignment: WrapCrossAlignment.center,
                                children: [
                                  _buildLinkBadge(peer.linkClass),
                                  if (shortPeerId.isNotEmpty)
                                    Text(
                                      'ID $shortPeerId',
                                      style: TextStyle(
                                        fontFamily: 'monospace',
                                        fontSize: 11,
                                        color: cs.onSurfaceVariant,
                                      ),
                                    ),
                                  if (peer.addresses.isNotEmpty)
                                    Text(
                                      peer.addresses.first,
                                      style: TextStyle(
                                        fontSize: 12,
                                        color: cs.onSurfaceVariant,
                                      ),
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                ],
                              ),
                            ],
                          ),
                        );

                        return Semantics(
                          key: ValueKey(peer.peerIdHex),
                          container: true,
                          label: peerSemanticLabel,
                          child: Card(
                            margin: EdgeInsets.zero,
                            shape: RoundedRectangleBorder(
                              borderRadius: BorderRadius.circular(16),
                              side: BorderSide(
                                color: hasStagedShare ? cs.primary : pb.borderSubtle,
                                width: hasStagedShare ? 1.5 : 1,
                              ),
                            ),
                            child: InkWell(
                              borderRadius: BorderRadius.circular(16),
                              onTap: hasStagedShare
                                  ? () => _pickAndSendFiles(targetAddrs: peer.addresses)
                                  : null,
                              child: Padding(
                                padding: const EdgeInsets.all(14),
                                child: LayoutBuilder(
                                  builder: (tileCtx, tileConstraints) {
                                    final stackActions = useTwoColumns ||
                                        tileConstraints.maxWidth < 500 ||
                                        MediaQuery.textScalerOf(tileCtx).scale(14) >= 20;
                                    final header = Row(
                                      crossAxisAlignment: CrossAxisAlignment.center,
                                      children: [
                                        avatar,
                                        const SizedBox(width: 12),
                                        peerDetails,
                                        if (!stackActions) ...[
                                          const SizedBox(width: 10),
                                          Wrap(
                                            spacing: 6,
                                            crossAxisAlignment: WrapCrossAlignment.center,
                                            children: actionButtons,
                                          ),
                                        ],
                                      ],
                                    );
                                    if (!stackActions) return header;
                                    return Column(
                                      crossAxisAlignment: CrossAxisAlignment.stretch,
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        header,
                                        const SizedBox(height: 12),
                                        Divider(height: 1, color: pb.borderSubtle),
                                        const SizedBox(height: 10),
                                        Wrap(
                                          alignment: WrapAlignment.end,
                                          crossAxisAlignment: WrapCrossAlignment.center,
                                          spacing: 6,
                                          runSpacing: 6,
                                          children: actionButtons,
                                        ),
                                      ],
                                    );
                                  },
                                ),
                              ),
                            ),
                          ),
                        );
                      }

                      if (useTwoColumns) {
                        final rowCount = (peers.length + 1) ~/ 2;
                        return ListView.separated(
                          padding: EdgeInsets.fromLTRB(hPad, 8, hPad, 16),
                          itemCount: rowCount,
                          separatorBuilder: (_, __) => const SizedBox(height: 12),
                          itemBuilder: (_, rowIdx) {
                            final leftIdx = rowIdx * 2;
                            final rightIdx = leftIdx + 1;
                            return Row(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Expanded(child: buildPeerCard(peers[leftIdx])),
                                const SizedBox(width: 12),
                                Expanded(
                                  child: rightIdx < peers.length
                                      ? buildPeerCard(peers[rightIdx])
                                      : const SizedBox.shrink(),
                                ),
                              ],
                            );
                          },
                        );
                      }

                      return ListView.separated(
                        padding: EdgeInsets.fromLTRB(hPad, 8, hPad, 16),
                        itemCount: peers.length,
                        separatorBuilder: (_, __) => const SizedBox(height: 10),
                        itemBuilder: (_, idx) => buildPeerCard(peers[idx]),
                      );
                    },
                  ),
          ),
        ],
      ),
    );

    if (!isDesktop) return scaffold;

    return CallbackShortcuts(
      bindings: <ShortcutActivator, VoidCallback>{
        SingleActivator(
          LogicalKeyboardKey.keyV,
          control: !Platform.isMacOS,
          meta: Platform.isMacOS,
        ): () {
          unawaited(_pasteFromClipboardAndStage());
        },
      },
      child: Focus(
        autofocus: true,
        child: scaffold,
      ),
    );
  }
}

