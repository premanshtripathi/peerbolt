// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import '../bridge_generated/models.dart';
import '../features/transfers/transfer_history_model.dart';

/// Extracts the most recent transfer timestamp per peer key from transfer history (#41f / F4).
///
/// Keys include lowercased `peerIdShort` (when available) and `name:<lowercased peerName>`
/// so discovered peers can be matched even when rotating discovery IDs are in use.
Map<String, DateTime> buildPeerRecencyIndex(List<TransferRecord> history) {
  final index = <String, DateTime>{};
  void recordKey(String key, DateTime ts) {
    final prev = index[key];
    if (prev == null || ts.isAfter(prev)) {
      index[key] = ts;
    }
  }

  for (final rec in history) {
    final shortId = rec.peerIdShort?.trim().toLowerCase();
    if (shortId != null && shortId.isNotEmpty) {
      recordKey('id:$shortId', rec.timestamp);
    }
    final name = rec.peerName.trim().toLowerCase();
    if (name.isNotEmpty) {
      recordKey('name:$name', rec.timestamp);
    }
  }
  return index;
}

DateTime? _lookupPeerRecency(FfiPeerInfo peer, Map<String, DateTime> recencyIndex) {
  if (recencyIndex.isEmpty) return null;
  DateTime? best;
  void consider(DateTime? candidate) {
    if (candidate == null) return;
    if (best == null || candidate.isAfter(best!)) {
      best = candidate;
    }
  }

  final trustedId = peer.trustedPeerIdHex?.trim().toLowerCase();
  if (trustedId != null && trustedId.isNotEmpty) {
    consider(recencyIndex['id:$trustedId']);
    if (trustedId.length >= 8) {
      consider(recencyIndex['id:${trustedId.substring(0, 8)}']);
    }
  }
  final pid = peer.peerIdHex.trim().toLowerCase();
  if (pid.isNotEmpty) {
    consider(recencyIndex['id:$pid']);
    if (pid.length >= 8) {
      consider(recencyIndex['id:${pid.substring(0, 8)}']);
    }
  }
  final name = peer.displayName.trim().toLowerCase();
  if (name.isNotEmpty) {
    consider(recencyIndex['name:$name']);
  }
  return best;
}

/// Sorts discovered peers with trusted peers first, then most recently used peers,
/// then alphabetically by display name (#41f / F4).
List<FfiPeerInfo> sortPeersByPriority(
  List<FfiPeerInfo> peers, {
  Map<String, DateTime> recencyIndex = const <String, DateTime>{},
}) {
  if (peers.length <= 1) return List<FfiPeerInfo>.from(peers);
  final sorted = List<FfiPeerInfo>.from(peers);
  sorted.sort((a, b) {
    if (a.isTrusted != b.isTrusted) {
      return a.isTrusted ? -1 : 1;
    }
    final aRecent = _lookupPeerRecency(a, recencyIndex);
    final bRecent = _lookupPeerRecency(b, recencyIndex);
    if (aRecent != null || bRecent != null) {
      if (aRecent == null) return 1;
      if (bRecent == null) return -1;
      final cmp = bRecent.compareTo(aRecent);
      if (cmp != 0) return cmp;
    }
    final nameCmp = a.displayName.toLowerCase().compareTo(b.displayName.toLowerCase());
    if (nameCmp != 0) return nameCmp;
    return a.peerIdHex.compareTo(b.peerIdHex);
  });
  return sorted;
}
