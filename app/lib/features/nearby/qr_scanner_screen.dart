// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:permission_handler/permission_handler.dart';

/// Camera QR scanner for Android pairing (`stsend://`, `ST-`, 6-digit PIN, or `WIFI:`).
class QrScannerScreen extends StatefulWidget {
  const QrScannerScreen({super.key});

  @override
  State<QrScannerScreen> createState() => _QrScannerScreenState();
}

class _QrScannerScreenState extends State<QrScannerScreen> {
  MobileScannerController? _controller;
  bool _handled = false;
  bool _checkingPermission = true;
  PermissionStatus _permissionStatus = PermissionStatus.denied;

  @override
  void initState() {
    super.initState();
    _ensureCameraPermission();
  }

  Future<void> _ensureCameraPermission() async {
    setState(() => _checkingPermission = true);
    var status = await Permission.camera.status;
    if (!status.isGranted) {
      status = await Permission.camera.request();
    }
    if (!mounted) return;
    if (status.isGranted) {
      _controller ??= MobileScannerController(
        detectionSpeed: DetectionSpeed.noDuplicates,
      );
    }
    setState(() {
      _permissionStatus = status;
      _checkingPermission = false;
    });
  }

  @override
  void dispose() {
    _controller?.dispose();
    super.dispose();
  }

  Future<void> _onDetect(BarcodeCapture capture) async {
    if (_handled) return;
    for (final barcode in capture.barcodes) {
      final raw = barcode.rawValue?.trim();
      if (raw != null && raw.isNotEmpty) {
        _handled = true;
        try {
          await _controller?.stop();
        } catch (_) {}
        if (!mounted) return;
        Navigator.of(context).pop(raw);
        return;
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final controller = _controller;

    return Scaffold(
      appBar: AppBar(
        title: const Text('Scan Pairing QR'),
        actions: [
          if (controller != null) ...[
            IconButton(
              icon: const Icon(Icons.flash_on),
              tooltip: 'Toggle Flashlight',
              onPressed: () => controller.toggleTorch(),
            ),
            IconButton(
              icon: const Icon(Icons.cameraswitch),
              tooltip: 'Switch Camera',
              onPressed: () => controller.switchCamera(),
            ),
          ],
        ],
      ),
      body: _checkingPermission
          ? const Center(child: CircularProgressIndicator())
          : !_permissionStatus.isGranted || controller == null
              ? Center(
                  child: Padding(
                    padding: const EdgeInsets.all(24),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        const Icon(Icons.camera_alt_outlined, size: 56),
                        const SizedBox(height: 16),
                        const Text(
                          'Camera permission is required to scan pairing QR codes.',
                          textAlign: TextAlign.center,
                        ),
                        const SizedBox(height: 16),
                        FilledButton(
                          onPressed: () async {
                            if (_permissionStatus.isPermanentlyDenied) {
                              await openAppSettings();
                            } else {
                              await _ensureCameraPermission();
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
                )
              : Stack(
                  children: [
                    MobileScanner(
                      controller: controller,
                      onDetect: _onDetect,
                      errorBuilder: (context, error, child) {
                        return Center(
                          child: Padding(
                            padding: const EdgeInsets.all(24),
                            child: Column(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                const Icon(Icons.error_outline, size: 48, color: Colors.red),
                                const SizedBox(height: 12),
                                Text(
                                  'Camera error: ${error.errorCode.name}',
                                  style: const TextStyle(fontWeight: FontWeight.bold),
                                ),
                                if (error.errorDetails?.message != null) ...[
                                  const SizedBox(height: 6),
                                  Text(
                                    error.errorDetails!.message!,
                                    textAlign: TextAlign.center,
                                  ),
                                ],
                                const SizedBox(height: 16),
                                OutlinedButton(
                                  onPressed: () => controller.start(),
                                  child: const Text('Retry Camera'),
                                ),
                              ],
                            ),
                          ),
                        );
                      },
                    ),
                    Align(
                      alignment: Alignment.bottomCenter,
                      child: Container(
                        width: double.infinity,
                        color: Colors.black54,
                        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 14),
                        child: const Text(
                          'Point the camera at a Straight Send pairing QR code',
                          textAlign: TextAlign.center,
                          style: TextStyle(color: Colors.white),
                        ),
                      ),
                    ),
                  ],
                ),
    );
  }
}
