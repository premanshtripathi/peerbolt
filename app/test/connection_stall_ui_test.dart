// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/engine_controller.dart';

void main() {
  test('surfaces Connecting stall hint only after 6s threshold', () async {
    var fakeNow = DateTime(2026, 11, 30, 12, 0, 0);
    final events = StreamController<FfiEngineEvent>.broadcast();
    final notifier = SessionConnectionNotifier.fromStreams(
      events.stream,
      clock: () => fakeNow,
    );

    events.add(const SessionStateEvent(session: 1, state: FfiSessionState.connecting));
    await Future<void>.delayed(Duration.zero);

    expect(
      buildStallDiagnosticHint(notifier.state, now: fakeNow.add(const Duration(seconds: 5))),
      isNull,
    );

    final hint = buildStallDiagnosticHint(
      notifier.state,
      now: fakeNow.add(const Duration(seconds: 6)),
    );
    expect(hint, isNotNull);
    expect(hint, contains('AP client isolation'));
    expect(hint, contains('41330–41349'));

    notifier.dispose();
    await events.close();
  });

  test('surfaces WaitingForAccept stall hint mentioning locked screen after 6s', () async {
    var fakeNow = DateTime(2026, 11, 30, 12, 0, 0);
    final events = StreamController<FfiEngineEvent>.broadcast();
    final notifier = SessionConnectionNotifier.fromStreams(
      events.stream,
      clock: () => fakeNow,
    );

    events.add(const SessionStateEvent(session: 2, state: FfiSessionState.waitingForAccept));
    await Future<void>.delayed(Duration.zero);

    final hint = buildStallDiagnosticHint(
      notifier.state,
      now: fakeNow.add(const Duration(seconds: 7)),
    );
    expect(hint, isNotNull);
    expect(hint, contains('screen is locked'));

    notifier.dispose();
    await events.close();
  });

  test('increments reconnect attempt counter and resets on streaming or engine restart', () async {
    final events = StreamController<FfiEngineEvent>.broadcast();
    final restarts = StreamController<int>.broadcast();
    final notifier = SessionConnectionNotifier.fromStreams(
      events.stream,
      restarts: restarts.stream,
    );

    events.add(const SessionStateEvent(
      session: 3,
      state: FfiSessionState.reconnecting,
      detail: 'Link dropped',
    ));
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state?.reconnectAttempts, 1);
    expect(buildStallDiagnosticHint(notifier.state), contains('Attempt #1'));
    expect(buildStallDiagnosticHint(notifier.state), contains('Link dropped'));

    events.add(const SessionStateEvent(
      session: 3,
      state: FfiSessionState.reconnecting,
      detail: 'Retrying socket',
    ));
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state?.reconnectAttempts, 2);
    expect(buildStallDiagnosticHint(notifier.state), contains('Attempt #2'));

    events.add(const SessionStateEvent(session: 3, state: FfiSessionState.streaming));
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state?.reconnectAttempts, 0);
    expect(buildStallDiagnosticHint(notifier.state), isNull);

    restarts.add(1);
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state, isNull);

    notifier.dispose();
    await events.close();
    await restarts.close();
  });

  test('SessionConnectionNotifier clears pairing state on PeerPairedEvent', () async {
    final events = StreamController<FfiEngineEvent>.broadcast();
    final notifier = SessionConnectionNotifier.fromStreams(events.stream);

    events.add(const SessionStateEvent(
      session: 77,
      state: FfiSessionState.handshaking,
      detail: 'Pairing',
    ));
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state?.session, 77);
    expect(notifier.state?.state, FfiSessionState.handshaking);

    events.add(const PeerPairedEvent(
      session: 77,
      peerId: '0123456789abcdef0123456789abcdef',
      peerName: 'Windows PC',
      trustLevel: FfiTrustLevel.trusted,
    ));
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state, isNull);

    notifier.dispose();
    await events.close();
  });
}
