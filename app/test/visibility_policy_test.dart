// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/visibility_policy.dart';

void main() {
  final t0 = DateTime.utc(2026, 12, 16, 12, 0, 0);

  group('VisibilityPolicy.resolveInitial', () {
    test('first-ever launch starts in Everyone with a 10-minute deadline', () {
      final res = VisibilityPolicy.resolveInitial({}, nowUtc: t0);
      expect(res.mode, FfiVisibilityMode.everyone);
      expect(res.remainingSecs, VisibilityPolicy.defaultEveryoneDurationSecs);
      expect(
        res.expiresAtMs,
        t0.millisecondsSinceEpoch +
            VisibilityPolicy.defaultEveryoneDurationSecs * 1000,
      );
    });

    test('legacy persisted Everyone without expiry timestamp reverts to Trusted Only', () {
      final res = VisibilityPolicy.resolveInitial(
        {'visibility': 'everyone'},
        nowUtc: t0,
      );
      expect(res.mode, FfiVisibilityMode.contacts);
      expect(res.remainingSecs, 0);
      expect(res.expiresAtMs, isNull);
    });

    test('expired Everyone reverts to Trusted Only on launch', () {
      final res = VisibilityPolicy.resolveInitial(
        {
          'visibility': 'everyone',
          'visibilityExpiresAtMs': t0.millisecondsSinceEpoch - 5000,
        },
        nowUtc: t0,
      );
      expect(res.mode, FfiVisibilityMode.contacts);
      expect(res.remainingSecs, 0);
      expect(res.expiresAtMs, isNull);
    });

    test('active unexpired Everyone resumes remaining countdown seconds', () {
      final res = VisibilityPolicy.resolveInitial(
        {
          'visibility': 'everyone',
          'visibilityExpiresAtMs': t0.millisecondsSinceEpoch + 185000,
        },
        nowUtc: t0,
      );
      expect(res.mode, FfiVisibilityMode.everyone);
      expect(res.remainingSecs, 185);
      expect(res.expiresAtMs, t0.millisecondsSinceEpoch + 185000);
    });

    test('clock-skewed far-future Everyone deadline is clamped to 10 minutes', () {
      final res = VisibilityPolicy.resolveInitial(
        {
          'visibility': 'everyone',
          'visibilityExpiresAtMs': t0.millisecondsSinceEpoch + 99999999,
        },
        nowUtc: t0,
      );
      expect(res.mode, FfiVisibilityMode.everyone);
      expect(res.remainingSecs, VisibilityPolicy.defaultEveryoneDurationSecs);
      expect(
        res.expiresAtMs,
        t0.millisecondsSinceEpoch +
            VisibilityPolicy.defaultEveryoneDurationSecs * 1000,
      );
    });

    test('Trusted Only and Off persist verbatim without countdown', () {
      final contacts = VisibilityPolicy.resolveInitial(
        {'visibility': 'contacts'},
        nowUtc: t0,
      );
      expect(contacts.mode, FfiVisibilityMode.contacts);
      expect(contacts.remainingSecs, 0);
      expect(contacts.expiresAtMs, isNull);

      final hidden = VisibilityPolicy.resolveInitial(
        {'visibility': 'hidden'},
        nowUtc: t0,
      );
      expect(hidden.mode, FfiVisibilityMode.hidden);
      expect(hidden.remainingSecs, 0);
      expect(hidden.expiresAtMs, isNull);
    });
  });
}
