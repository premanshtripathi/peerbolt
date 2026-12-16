// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';

import '../features/transfers/transfer_history_model.dart';

/// Current schema versions for Flutter-managed local persistence files (N4).
const int kSettingsSchemaVersion = 1;
const int kHistorySchemaVersion = 1;
const int kWrappedIdentitySchemaVersion = 1;

/// Magic bytes (`"PBI1"`) and header length for versioned Rust `identity.key` files.
const List<int> kIdentityFileMagic = <int>[0x50, 0x42, 0x49, 0x31];
const int kIdentityFileVersion = 1;
const int kIdentityFileHeaderLen = 8;

class SettingsDecodeResult {
  final Map<String, dynamic> data;
  final bool migratedFromLegacy;
  final int detectedVersion;

  const SettingsDecodeResult({
    required this.data,
    required this.migratedFromLegacy,
    required this.detectedVersion,
  });
}

class HistoryDecodeResult {
  final List<TransferRecord> records;
  final bool migratedFromLegacy;
  final int detectedVersion;

  const HistoryDecodeResult({
    required this.records,
    required this.migratedFromLegacy,
    required this.detectedVersion,
  });
}

class WrappedIdentityDecodeResult {
  final String? payload;
  final bool migratedFromLegacy;
  final bool unsupportedVersion;
  final int detectedVersion;

  const WrappedIdentityDecodeResult({
    required this.payload,
    required this.migratedFromLegacy,
    required this.unsupportedVersion,
    required this.detectedVersion,
  });
}

/// Versioned local file codecs and v0 to v1 migration helpers (N4).
class PersistedFormats {
  PersistedFormats._();

  static String encodeSettingsJson(Map<String, dynamic> fields) {
    final normalized = <String, dynamic>{
      'schemaVersion': kSettingsSchemaVersion,
      ...fields,
    };
    normalized['schemaVersion'] = kSettingsSchemaVersion;
    return jsonEncode(normalized);
  }

  static SettingsDecodeResult decodeSettingsJson(String raw) {
    final decoded = jsonDecode(raw);
    if (decoded is! Map<String, dynamic>) {
      return const SettingsDecodeResult(
        data: <String, dynamic>{},
        migratedFromLegacy: false,
        detectedVersion: 0,
      );
    }
    final rawVer = decoded['schemaVersion'];
    final version = rawVer is int ? rawVer : 0;
    if (version == 0) {
      final upgraded = <String, dynamic>{
        'schemaVersion': kSettingsSchemaVersion,
        ...decoded,
      };
      return SettingsDecodeResult(
        data: upgraded,
        migratedFromLegacy: true,
        detectedVersion: 0,
      );
    }
    return SettingsDecodeResult(
      data: Map<String, dynamic>.from(decoded),
      migratedFromLegacy: false,
      detectedVersion: version,
    );
  }

  static String encodeHistoryJson(List<TransferRecord> records) {
    return jsonEncode(<String, dynamic>{
      'schemaVersion': kHistorySchemaVersion,
      'records': records.map((r) => r.toJson()).toList(),
    });
  }

  static HistoryDecodeResult decodeHistoryJson(String raw) {
    final decoded = jsonDecode(raw);
    if (decoded is List) {
      final items = decoded
          .whereType<Map<String, dynamic>>()
          .map(TransferRecord.fromJson)
          .toList();
      return HistoryDecodeResult(
        records: items,
        migratedFromLegacy: true,
        detectedVersion: 0,
      );
    }
    if (decoded is Map<String, dynamic>) {
      final rawVer = decoded['schemaVersion'];
      final version = rawVer is int ? rawVer : 0;
      final rawList = decoded['records'];
      final items = rawList is List
          ? rawList
              .whereType<Map<String, dynamic>>()
              .map(TransferRecord.fromJson)
              .toList()
          : <TransferRecord>[];
      return HistoryDecodeResult(
        records: items,
        migratedFromLegacy: version == 0,
        detectedVersion: version,
      );
    }
    return const HistoryDecodeResult(
      records: <TransferRecord>[],
      migratedFromLegacy: false,
      detectedVersion: 0,
    );
  }

  /// Extracts a 64-char lowercase hex secret key from either:
  /// - v1 versioned 40-byte `PBI1` `identity.key`, or
  /// - legacy v0 32-byte raw `identity.key`.
  static String? extractIdentityKeyHexFromFileBytes(List<int> bytes) {
    if (bytes.length >= kIdentityFileHeaderLen &&
        bytes[0] == kIdentityFileMagic[0] &&
        bytes[1] == kIdentityFileMagic[1] &&
        bytes[2] == kIdentityFileMagic[2] &&
        bytes[3] == kIdentityFileMagic[3]) {
      final version = (bytes[4] << 8) | bytes[5];
      if (version != kIdentityFileVersion ||
          bytes[6] != 0 ||
          bytes[7] != 0 ||
          bytes.length != kIdentityFileHeaderLen + 32) {
        return null;
      }
      return _bytesToHex(bytes.sublist(kIdentityFileHeaderLen));
    }
    if (bytes.length == 32) {
      return _bytesToHex(bytes);
    }
    return null;
  }

  static String encodeWrappedIdentityFile(String payload) {
    return jsonEncode(<String, dynamic>{
      'schemaVersion': kWrappedIdentitySchemaVersion,
      'payload': payload.trim(),
    });
  }

  static WrappedIdentityDecodeResult decodeWrappedIdentityFile(String raw) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) {
      return const WrappedIdentityDecodeResult(
        payload: null,
        migratedFromLegacy: false,
        unsupportedVersion: false,
        detectedVersion: 0,
      );
    }
    if (trimmed.startsWith('{')) {
      final decoded = jsonDecode(trimmed);
      if (decoded is Map<String, dynamic>) {
        final rawVer = decoded['schemaVersion'];
        final version = rawVer is int ? rawVer : 0;
        if (version > kWrappedIdentitySchemaVersion) {
          return WrappedIdentityDecodeResult(
            payload: null,
            migratedFromLegacy: false,
            unsupportedVersion: true,
            detectedVersion: version,
          );
        }
        final payload = (decoded['payload'] as String?)?.trim();
        return WrappedIdentityDecodeResult(
          payload: (payload != null && payload.isNotEmpty) ? payload : null,
          migratedFromLegacy: version == 0,
          unsupportedVersion: false,
          detectedVersion: version,
        );
      }
    }
    return WrappedIdentityDecodeResult(
      payload: trimmed,
      migratedFromLegacy: true,
      unsupportedVersion: false,
      detectedVersion: 0,
    );
  }

  static String _bytesToHex(List<int> bytes) =>
      bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join();
}
