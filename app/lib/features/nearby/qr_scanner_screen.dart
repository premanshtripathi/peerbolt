// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:permission_handler/permission_handler.dart';
import '../../l10n/l10n.dart';
import '../../native_channels/platform_channels.dart';

/// Pure-FOSS camera QR scanner for Android pairing (`peerbolt://`, `PB-`, 6-digit PIN, or `WIFI:`).
///
/// Requests camera permission just-in-time and launches PeerBolt's native
/// Jetpack CameraX + ZXing Core `QrScannerActivity` (zero Google ML Kit blobs).
class QrScannerScreen extends StatefulWidget {
  const QrScannerScreen({super.key});

  @override
  State<QrScannerScreen> createState() => _QrScannerScreenState();
}

class _QrScannerScreenState extends State<QrScannerScreen> {
  bool _checkingPermission = true;
  bool _launchingScanner = false;
  PermissionStatus _permissionStatus = PermissionStatus.denied;

  @override
  void initState() {
    super.initState();
    _ensureCameraPermissionAndScan();
  }

  Future<void> _ensureCameraPermissionAndScan() async {
    if (mounted) {
      setState(() => _checkingPermission = true);
    }
    var status = await Permission.camera.status;
    if (!status.isGranted) {
      status = await Permission.camera.request();
    }
    if (!mounted) return;
    setState(() {
      _permissionStatus = status;
      _checkingPermission = false;
    });

    if (status.isGranted && !_launchingScanner) {
      await _launchNativeScanner();
    }
  }

  Future<void> _launchNativeScanner() async {
    if (_launchingScanner) return;
    setState(() => _launchingScanner = true);
    final title = context.l10n.qrScanTitle;
    final hint = context.l10n.qrPointCameraHint;
    final scanned = await PeerBoltPlatformChannel.scanQrCode(
      title: title,
      hint: hint,
    );
    if (!mounted) return;
    Navigator.of(context).pop(scanned);
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: Text(context.l10n.qrScanTitle),
      ),
      body: _checkingPermission || _launchingScanner
          ? const Center(child: CircularProgressIndicator())
          : Center(
              child: Padding(
                padding: const EdgeInsets.all(24),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Icon(Icons.camera_alt_outlined, size: 56),
                    const SizedBox(height: 16),
                    Text(
                      context.l10n.qrCameraPermissionRequired,
                      textAlign: TextAlign.center,
                    ),
                    const SizedBox(height: 16),
                    FilledButton(
                      onPressed: () async {
                        if (_permissionStatus.isPermanentlyDenied) {
                          await openAppSettings();
                        } else {
                          await _ensureCameraPermissionAndScan();
                        }
                      },
                      child: Text(
                        _permissionStatus.isPermanentlyDenied
                            ? 'Open App Settings'
                            : 'Grant Camera Permission',
                      ),
                    ),
                  ],
                ),
              ),
            ),
    );
  }
}
