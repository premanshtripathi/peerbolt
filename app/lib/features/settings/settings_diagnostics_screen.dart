import 'dart:convert';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../../core/engine_controller.dart';

/// Settings and Privacy-Preserving Diagnostics Screen (§9.5, §10.2).
class SettingsDiagnosticsScreen extends ConsumerStatefulWidget {
  const SettingsDiagnosticsScreen({super.key});

  @override
  ConsumerState<SettingsDiagnosticsScreen> createState() => _SettingsDiagnosticsScreenState();
}

class _SettingsDiagnosticsScreenState extends ConsumerState<SettingsDiagnosticsScreen> {
  String _linkPreference = 'all'; // 'all', 'prefer_wired', 'wired_only'
  bool _unredactedLogging = false;

  void _showDiagnosticsModal() async {
    final engine = ref.read(engineServiceProvider);
    dynamic diagData;
    try {
      diagData = engine.getDiagnostics();
    } catch (e) {
      diagData = {'error': e.toString()};
    }

    final formattedJson = const JsonEncoder.withIndent('  ').convert(diagData);

    if (!mounted) return;

    showModalBottomSheet(
      context: context,
      isScrollControlled: true,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
      ),
      builder: (ctx) => DraggableScrollableSheet(
        initialChildSize: 0.7,
        maxChildSize: 0.95,
        minChildSize: 0.4,
        expand: false,
        builder: (ctx, scrollController) => Padding(
          padding: const EdgeInsets.all(16.0),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  const Text(
                    'Redacted Diagnostics Export',
                    style: TextStyle(fontWeight: FontWeight.bold, fontSize: 16),
                  ),
                  IconButton(
                    icon: const Icon(Icons.copy),
                    tooltip: 'Copy to clipboard',
                    onPressed: () {
                      Clipboard.setData(ClipboardData(text: formattedJson));
                      ScaffoldMessenger.of(context).showSnackBar(
                        const SnackBar(content: Text('Diagnostics copied to clipboard')),
                      );
                    },
                  ),
                ],
              ),
              const Text(
                'Confidential data (paths, device names, IPs) are hashed or redacted.',
                style: TextStyle(fontSize: 12, color: Colors.grey),
              ),
              const Divider(),
              Expanded(
                child: Container(
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: Colors.black.withOpacity(0.04),
                    borderRadius: BorderRadius.circular(8),
                  ),
                  child: SingleChildScrollView(
                    controller: scrollController,
                    child: SelectableText(
                      formattedJson,
                      style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('Settings & Diagnostics'),
      ),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          // Link Preferences
          Text(
            'Link Preferences (§4.4, §9.5)',
            style: Theme.of(context).textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
          ),
          const SizedBox(height: 8),
          RadioListTile<String>(
            title: const Text('Use all available links (Aggressive LAN)'),
            subtitle: const Text('Races Thunderbolt, 2.5G/1G Ethernet, and Wi-Fi simultaneously'),
            value: 'all',
            groupValue: _linkPreference,
            onChanged: (val) => setState(() => _linkPreference = val ?? 'all'),
          ),
          RadioListTile<String>(
            title: const Text('Prefer wired links'),
            subtitle: const Text('Prioritizes Thunderbolt and Ethernet over Wi-Fi'),
            value: 'prefer_wired',
            groupValue: _linkPreference,
            onChanged: (val) => setState(() => _linkPreference = val ?? 'prefer_wired'),
          ),
          RadioListTile<String>(
            title: const Text('Wired only'),
            subtitle: const Text('Disables transfers over wireless adapters'),
            value: 'wired_only',
            groupValue: _linkPreference,
            onChanged: (val) => setState(() => _linkPreference = val ?? 'wired_only'),
          ),

          const Divider(height: 32),

          // Privacy & Logging
          Text(
            'Privacy & Logging (§9.5)',
            style: Theme.of(context).textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
          ),
          SwitchListTile(
            title: const Text('Unredacted Debug Logging'),
            subtitle: const Text(
              'Includes exact file names and IP addresses in logs. Keep disabled for privacy.',
            ),
            value: _unredactedLogging,
            onChanged: (val) {
              setState(() => _unredactedLogging = val);
            },
          ),
          const SizedBox(height: 12),
          OutlinedButton.icon(
            icon: const Icon(Icons.analytics_outlined),
            label: const Text('View Redacted Diagnostics Export'),
            onPressed: _showDiagnosticsModal,
          ),
        ],
      ),
    );
  }
}

