// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import '../bridge_generated/models.dart';

/// Resolved startup visibility state after evaluating persisted `settings.json`.
class VisibilityResolution {
  final FfiVisibilityMode mode;
  final int remainingSecs;
  final int? expiresAtMs;

  const VisibilityResolution({
    required this.mode,
    required this.remainingSecs,
    required this.expiresAtMs,
  });
}

/// Cross-OS visibility policy (§4.3 / §10.2):
/// - First launch starts in `Everyone` for 10 minutes, then drops to `Trusted Only`.
/// - Persisted `Everyone` never stays sticky across cold boots once its deadline passes
///   (or when upgrading from legacy settings without `visibilityExpiresAtMs`).
/// - Explicit `Trusted Only` (`contacts`) and `Off` (`hidden`) persist as-is.
class VisibilityPolicy {
  static const int defaultEveryoneDurationSecs = 600;

  static int remainingSeconds(int expiresAtMs, {DateTime? nowUtc}) {
    final nowMs = (nowUtc ?? DateTime.now().toUtc()).millisecondsSinceEpoch;
    final diffMs = expiresAtMs - nowMs;
    if (diffMs <= 0) return 0;
    return (diffMs / 1000).ceil();
  }

  static VisibilityResolution resolveInitial(
    Map<String, dynamic> saved, {
    DateTime? nowUtc,
  }) {
    final now = (nowUtc ?? DateTime.now().toUtc()).toUtc();
    final nowMs = now.millisecondsSinceEpoch;
    final rawVis = saved['visibility'];

    // Brand-new install: start in Everyone for 10 minutes, then drop to Trusted Only.
    if (rawVis == null) {
      return VisibilityResolution(
        mode: FfiVisibilityMode.everyone,
        remainingSecs: defaultEveryoneDurationSecs,
        expiresAtMs: nowMs + defaultEveryoneDurationSecs * 1000,
      );
    }

    final parsed = FfiVisibilityMode.fromJson(rawVis);
    if (parsed != FfiVisibilityMode.everyone) {
      return VisibilityResolution(
        mode: parsed,
        remainingSecs: 0,
        expiresAtMs: null,
      );
    }

    final rawExpiry = saved['visibilityExpiresAtMs'];
    final expiryMs = rawExpiry is int
        ? rawExpiry
        : (rawExpiry is num ? rawExpiry.toInt() : null);
    if (expiryMs == null) {
      return const VisibilityResolution(
        mode: FfiVisibilityMode.contacts,
        remainingSecs: 0,
        expiresAtMs: null,
      );
    }

    final rem = remainingSeconds(expiryMs, nowUtc: now);
    if (rem <= 0) {
      return const VisibilityResolution(
        mode: FfiVisibilityMode.contacts,
        remainingSecs: 0,
        expiresAtMs: null,
      );
    }

    // Clamp to 10 minutes so backward wall-clock jumps cannot extend Everyone indefinitely.
    final clampedSecs =
        rem > defaultEveryoneDurationSecs ? defaultEveryoneDurationSecs : rem;
    return VisibilityResolution(
      mode: FfiVisibilityMode.everyone,
      remainingSecs: clampedSecs,
      expiresAtMs: nowMs + clampedSecs * 1000,
    );
  }
}
