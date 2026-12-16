// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:io';

import '../bridge_generated/models.dart';
import '../features/transfers/transfer_history_model.dart';
import 'anonymous_stats.dart';
import 'brand_config.dart';

/// Builds and saves a compact, sanitized diagnostics report for bug reports (#37, #38).
class DiagnosticsExporter {
  static const int maxWireErrors = 200;
  static const int maxEngineEntries = 200;
  static const int rollingLogTotalCapBytes = 5000000;

  /// Strips local usernames/paths and IPv4 literals unless `unredacted == true`.
  static String sanitizeText(String input, {bool unredacted = false}) {
    if (unredacted) return input;
    var out = AnonymousStatsEvent.scrubPathsForCrashReport(input);
    out = out.replaceAllMapped(
      RegExp(r'(?<![A-Za-z0-9._])(?:\d{1,3}\.){3}\d{1,3}(?![A-Za-z0-9._])'),
      (m) {
        final parts = m.group(0)!.split('.');
        final valid = parts.every((p) {
          final v = int.tryParse(p);
          return v != null && v >= 0 && v <= 255;
        });
        return valid ? '<ip>' : m.group(0)!;
      },
    );
    return out;
  }

  /// Summarizes scanned network interfaces without exposing raw IP addresses.
  static Map<String, dynamic> summarizeInterfaces(List<FfiInterfaceInfo> ifaces) {
    final items = <Map<String, dynamic>>[];
    for (final iface in ifaces) {
      items.add({
        'link_class': iface.linkClass.displayName,
        'is_excluded': iface.isExcluded,
        'ip_count': iface.ipAddresses.length,
        'ipv4_cidr_count': iface.ipv4Cidrs.length,
        'speed_bps': iface.speedBps,
      });
    }
    return {
      'total_count': ifaces.length,
      'active_count': ifaces.where((i) => !i.isExcluded).length,
      'interfaces': items,
    };
  }

  /// Collects up to the last 200 sanitized wire error codes / engine errors (#38).
  static List<Map<String, dynamic>> extractRecentWireErrors({
    required dynamic engineDiagnostics,
    required List<TransferRecord> history,
    bool unredacted = false,
    int limit = maxWireErrors,
  }) {
    final errors = <Map<String, dynamic>>[];

    for (final rec in history) {
      if (rec.errorCode != null || rec.wireErrorCode != null) {
        errors.add({
          'source': 'transfer_history',
          'timestamp_ms': rec.timestamp.millisecondsSinceEpoch,
          'session': rec.session,
          'code': AnonymousStatsEvent.sanitizeErrorCode(
            rec.errorCode,
            rec.wireErrorCode,
          ),
          if (rec.wireErrorCode != null) 'wire_code': rec.wireErrorCode,
          if (rec.errorDetail != null && rec.errorDetail!.isNotEmpty)
            'detail': sanitizeText(rec.errorDetail!, unredacted: unredacted),
        });
      }
      if (errors.length >= limit) break;
    }

    if (errors.length < limit && engineDiagnostics is List) {
      for (final raw in engineDiagnostics.reversed) {
        if (raw is! Map) continue;
        final lvl = (raw['level'] ?? '').toString().toLowerCase();
        if (lvl != 'error' && lvl != 'warn') continue;
        final msg = (raw['message'] ?? '').toString();
        final detail = raw['detail']?.toString();
        errors.add({
          'source': 'engine_buffer',
          'timestamp_ms': raw['timestamp_millis'],
          'level': raw['level'],
          if (raw['session'] != null) 'session': raw['session'],
          'message': sanitizeText(msg, unredacted: unredacted),
          if (detail != null && detail.isNotEmpty)
            'detail': sanitizeText(detail, unredacted: unredacted),
        });
        if (errors.length >= limit) break;
      }
    }

    return errors.take(limit).toList();
  }

  /// Compiles the full sanitized diagnostics JSON report (#38).
  static Map<String, dynamic> buildReport({
    required String appVersion,
    required String osName,
    required String osVersion,
    required bool telemetryCompiledOut,
    required bool anonymousStatsEnabled,
    required bool hardwareKeyWrapActive,
    required bool hasWrappedIdentityKeyFile,
    required bool hasPlaintextIdentityKeyFile,
    required String defaultCollisionPolicy,
    required Map<String, String>? cryptoBackend,
    required int localPort,
    required String visibility,
    required String linkPreference,
    required List<FfiInterfaceInfo> interfaces,
    required String firewallStatus,
    required bool unredactedLogging,
    required bool logFileExists,
    required int logSizeBytes,
    required dynamic engineDiagnostics,
    required List<TransferRecord> history,
  }) {
    final sanitizedEngineEntries = <dynamic>[];
    if (engineDiagnostics is List) {
      final tail = engineDiagnostics.length > maxEngineEntries
          ? engineDiagnostics.sublist(engineDiagnostics.length - maxEngineEntries)
          : engineDiagnostics;
      for (final item in tail) {
        if (item is Map) {
          sanitizedEngineEntries.add({
            'timestamp_millis': item['timestamp_millis'],
            'level': item['level'],
            if (item['session'] != null) 'session': item['session'],
            'message': sanitizeText(
              (item['message'] ?? '').toString(),
              unredacted: unredactedLogging,
            ),
            if (item['detail'] != null)
              'detail': sanitizeText(
                item['detail'].toString(),
                unredacted: unredactedLogging,
              ),
          });
        }
      }
    }

    return <String, dynamic>{
      'schema_version': 1,
      'generated_at_utc': DateTime.now().toUtc().toIso8601String(),
      'app': {
        'name': BrandConfig.appName,
        'version': appVersion,
        'os': osName,
        'os_version': osVersion,
        'telemetry_compiled_out': telemetryCompiledOut,
        'anonymous_stats_enabled': !telemetryCompiledOut && anonymousStatsEnabled,
      },
      'security': {
        'hardware_keywrap_active': hardwareKeyWrapActive,
        'wrapped_identity_key_file': hasWrappedIdentityKeyFile,
        'plaintext_identity_key_file': hasPlaintextIdentityKeyFile,
        'default_collision_policy': defaultCollisionPolicy,
        if (cryptoBackend != null) 'crypto_backend': cryptoBackend,
      },
      'network': {
        'listen_port': localPort,
        'visibility': visibility,
        'link_preference': linkPreference,
        'firewall_status': firewallStatus,
        'interface_summary': summarizeInterfaces(interfaces),
      },
      'logging': {
        'unredacted_logging': unredactedLogging,
        'log_file_exists': logFileExists,
        'log_size_bytes': logSizeBytes,
        'log_cap_bytes': rollingLogTotalCapBytes,
      },
      'recent_transfer_telemetry': history
          .where((r) => r.stageAttribution != null || r.tcpStats != null)
          .take(10)
          .map((r) => {
                'session': r.session,
                'direction': r.direction.name,
                'avg_speed_mbps': double.parse(r.avgSpeedMBps.toStringAsFixed(2)),
                if (r.stageAttribution != null) 'stage_attribution': r.stageAttribution,
                if (r.tcpStats != null) 'tcp_stats': r.tcpStats,
              })
          .toList(),
      'recent_wire_errors': extractRecentWireErrors(
        engineDiagnostics: engineDiagnostics,
        history: history,
        unredacted: unredactedLogging,
      ),
      'engine_diagnostics': sanitizedEngineEntries,
    };
  }

  /// Writes the formatted diagnostics JSON report to `destDir` and returns the created file path.
  static Future<String> saveReportToDirectory({
    required Map<String, dynamic> report,
    required String destDir,
    DateTime? now,
  }) async {
    final ts = (now ?? DateTime.now()).toUtc();
    String two(int v) => v.toString().padLeft(2, '0');
    final stamp =
        '${ts.year}${two(ts.month)}${two(ts.day)}_${two(ts.hour)}${two(ts.minute)}${two(ts.second)}';
    final dir = Directory(destDir);
    if (!await dir.exists()) {
      await dir.create(recursive: true);
    }
    final filename = 'peerbolt-diagnostics-$stamp.json';
    final file = File('$destDir${Platform.pathSeparator}$filename');
    final encoded = const JsonEncoder.withIndent('  ').convert(report);
    await file.writeAsString(encoded, flush: true);
    return file.path;
  }

  /// Builds a pre-filled GitHub issue URL referencing the sanitized diagnostics bundle (#41f / F8).
  static String buildGitHubIssueUrl({
    required String baseIssueUrl,
    required String appName,
    required String appVersion,
    required String platform,
    String? osVersion,
    String? cryptoBackend,
    String? savedFileName,
  }) {
    final baseUri = Uri.parse(baseIssueUrl);
    final osLine = (osVersion != null && osVersion.trim().isNotEmpty)
        ? '$platform ($osVersion)'
        : platform;
    final bodyLines = <String>[
      '### Describe the issue',
      '<!-- Briefly describe what happened and what you expected. -->',
      '',
      '### Steps to reproduce',
      '1. ',
      '2. ',
      '',
      '### Environment (auto-filled)',
      '- **App:** $appName $appVersion',
      '- **OS:** $osLine',
      if (cryptoBackend != null && cryptoBackend.trim().isNotEmpty)
        '- **Crypto backend:** $cryptoBackend',
      '',
      '### Sanitized Diagnostics',
      if (savedFileName != null && savedFileName.trim().isNotEmpty)
        'Attached/copied sanitized diagnostics (`$savedFileName` — usernames, file paths, and IP addresses stripped).'
      else
        'The sanitized diagnostics JSON has been copied to your clipboard — paste it inside a code block below:',
      '```json',
      '<!-- Paste sanitized diagnostics JSON here -->',
      '```',
    ];
    final query = Map<String, String>.from(baseUri.queryParameters);
    query['title'] = '[$platform] ';
    query['body'] = bodyLines.join('\n');
    return baseUri.replace(queryParameters: query).toString();
  }
}
