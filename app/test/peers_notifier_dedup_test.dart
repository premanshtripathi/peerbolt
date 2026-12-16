// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:async';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/engine_controller.dart';

FfiPeerInfo _peer({
  required String id,
  required List<String> addrs,
  String name = 'Linux Laptop',
  String deviceClass = 'desktop',
  String? deviceOs = 'linux',
  int lastSeenMs = 1000,
}) {
  return FfiPeerInfo(
    peerIdHex: id,
    displayName: name,
    deviceClass: deviceClass,
    deviceOs: deviceOs,
    addresses: addrs,
    linkClass: FfiLinkClass.wifi5or6GHz,
    lastSeenEpochMs: lastSeenMs,
  );
}

void main() {
  test('deduplicates same-host port shift 41330 -> 41331 and purges stale port', () async {
    final events = StreamController<FfiEngineEvent>.broadcast();
    final notifier = PeersNotifier.fromStreams(events.stream);

    events.add(PeerFoundEvent(_peer(
      id: 'aaaa0000aaaa0000aaaa0000aaaa0000',
      addrs: ['192.168.1.50:41330'],
      lastSeenMs: 1000,
    )));
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state.length, 1);
    expect(notifier.state.first.addresses, ['192.168.1.50:41330']);

    // Peer restarts on 41331 with new token (UDP beacon without OS metadata yet)
    events.add(PeerFoundEvent(_peer(
      id: 'bbbb1111bbbb1111bbbb1111bbbb1111',
      addrs: ['192.168.1.50:41331'],
      deviceOs: null,
      lastSeenMs: 2000,
    )));
    await Future<void>.delayed(Duration.zero);

    expect(notifier.state.length, 1);
    expect(notifier.state.first.peerIdHex, 'bbbb1111bbbb1111bbbb1111bbbb1111');
    expect(notifier.state.first.addresses, ['192.168.1.50:41331']);
    expect(notifier.state.first.deviceOs, 'linux');

    notifier.dispose();
    await events.close();
  });

  test('preserves multi-interface addresses for same token and handles instant PeerLost', () async {
    final events = StreamController<FfiEngineEvent>.broadcast();
    final restarts = StreamController<int>.broadcast();
    final notifier = PeersNotifier.fromStreams(events.stream, restarts: restarts.stream);

    events.add(PeerFoundEvent(_peer(
      id: 'cccc2222cccc2222cccc2222cccc2222',
      addrs: ['192.168.1.50:41330'],
    )));
    events.add(PeerUpdatedEvent(_peer(
      id: 'cccc2222cccc2222cccc2222cccc2222',
      addrs: ['10.0.0.50:41330'],
      lastSeenMs: 2000,
    )));
    await Future<void>.delayed(Duration.zero);

    expect(notifier.state.length, 1);
    expect(notifier.state.first.addresses.toSet(), {
      '192.168.1.50:41330',
      '10.0.0.50:41330',
    });

    // Instant removal on PeerLost
    events.add(const PeerLostEvent('cccc2222cccc2222cccc2222cccc2222'));
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state, isEmpty);

    // Engine restart clears peer list
    events.add(PeerFoundEvent(_peer(
      id: 'dddd3333dddd3333dddd3333dddd3333',
      addrs: ['192.168.1.99:41330'],
    )));
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state.length, 1);

    restarts.add(1);
    await Future<void>.delayed(Duration.zero);
    expect(notifier.state, isEmpty);

    notifier.dispose();
    await events.close();
    await restarts.close();
  });

  test('keeps distinct loopback peers separate on different ports', () async {
    final events = StreamController<FfiEngineEvent>.broadcast();
    final notifier = PeersNotifier.fromStreams(events.stream);

    events.add(PeerFoundEvent(_peer(
      id: '11110000111100001111000011110000',
      addrs: ['127.0.0.1:41330'],
      name: 'Node A',
    )));
    events.add(PeerFoundEvent(_peer(
      id: '22220000222200002222000022220000',
      addrs: ['127.0.0.1:41331'],
      name: 'Node B',
    )));
    await Future<void>.delayed(Duration.zero);

    expect(notifier.state.length, 2);

    notifier.dispose();
    await events.close();
  });
}
