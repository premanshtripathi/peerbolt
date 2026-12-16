// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/diagnostics_export.dart';
import 'package:peerbolt/core/engine_controller.dart';
import 'package:peerbolt/core/peer_sorting.dart';
import 'package:peerbolt/features/transfers/transfer_history_model.dart';
import 'package:peerbolt/native_channels/platform_channels.dart';

FfiPeerInfo _peer({
  required String id,
  required String name,
  bool trusted = false,
  String? trustedId,
}) {
  return FfiPeerInfo(
    peerIdHex: id,
    displayName: name,
    deviceClass: 'desktop',
    addresses: const ['192.168.1.10:41330'],
    linkClass: FfiLinkClass.wifi5or6GHz,
    lastSeenEpochMs: 1000,
    isTrusted: trusted,
    trustedPeerIdHex: trustedId,
  );
}

TransferRecord _rec({
  required String peerName,
  String? peerIdShort,
  required DateTime ts,
}) {
  return TransferRecord(
    id: 'rec_${ts.millisecondsSinceEpoch}',
    session: 1,
    direction: TransferDirection.sent,
    status: TransferStatus.completed,
    peerName: peerName,
    fileNames: const ['demo.txt'],
    fileCount: 1,
    bytesTransferred: 128,
    totalBytes: 128,
    durationMs: 10,
    avgSpeedMBps: 1.0,
    peakSpeedMBps: 1.0,
    timestamp: ts,
    peerIdShort: peerIdShort,
  );
}

void main() {
  test('F2 & F3: AppSettings defaults clipboard auto-clear and launchAtLogin to OFF', () {
    const settings = AppSettings(
      deviceName: 'Workstation',
      downloadDir: '/tmp/downloads',
      defaultDownloadDir: '/tmp/downloads',
    );
    expect(settings.clipboardAutoClearSeconds, 0);
    expect(settings.launchAtLogin, isFalse);
  });

  test('F3: Linux XDG autostart path and .desktop entry formatting', () {
    final xdgPath = PeerBoltPlatformChannel.resolveLinuxAutostartPath(
      env: const {'XDG_CONFIG_HOME': '/tmp/xdg', 'HOME': '/home/alice'},
    );
    expect(xdgPath, '/tmp/xdg/autostart/peerbolt.desktop');

    final homePath = PeerBoltPlatformChannel.resolveLinuxAutostartPath(
      env: const {'HOME': '/home/alice'},
    );
    expect(homePath, '/home/alice/.config/autostart/peerbolt.desktop');

    final desktop = PeerBoltPlatformChannel.buildLinuxAutostartDesktopEntry(
      execPath: '/opt/My Apps/PeerBolt/peerbolt',
    );
    expect(desktop, contains('Exec="/opt/My Apps/PeerBolt/peerbolt"'));
    expect(desktop, contains('X-GNOME-Autostart-enabled=true'));
  });

  test('F4: sortPeersByPriority places trusted and recently used peers first', () {
    final pUntrustedOld = _peer(id: 'aaaa1111bbbb2222', name: 'Alpha');
    final pUntrustedRecent = _peer(id: 'cccc3333dddd4444', name: 'Zeta');
    final pTrustedOlder = _peer(
      id: 'eeee5555ffff6666',
      name: 'Beta',
      trusted: true,
      trustedId: 'eeee5555ffff6666',
    );
    final pTrustedNewest = _peer(
      id: '1111222233334444',
      name: 'Gamma',
      trusted: true,
      trustedId: '1111222233334444',
    );

    final history = [
      _rec(
        peerName: 'Beta',
        peerIdShort: 'eeee5555',
        ts: DateTime.utc(2026, 12, 10, 10, 0),
      ),
      _rec(
        peerName: 'Gamma',
        peerIdShort: '11112222',
        ts: DateTime.utc(2026, 12, 10, 12, 0),
      ),
      _rec(
        peerName: 'Zeta',
        peerIdShort: 'cccc3333',
        ts: DateTime.utc(2026, 12, 10, 11, 0),
      ),
    ];

    final sorted = sortPeersByPriority(
      [pUntrustedOld, pUntrustedRecent, pTrustedOlder, pTrustedNewest],
      recencyIndex: buildPeerRecencyIndex(history),
    );

    expect(
      sorted.map((p) => p.displayName).toList(),
      ['Gamma', 'Beta', 'Zeta', 'Alpha'],
    );
  });

  test('F8: buildGitHubIssueUrl pre-fills OS, version, and diagnostics prompt', () {
    final url = DiagnosticsExporter.buildGitHubIssueUrl(
      baseIssueUrl: 'https://github.com/premanshtripathi/peerbolt/issues/new',
      appName: 'PeerBolt',
      appVersion: '0.0.1-dev',
      platform: 'linux',
      osVersion: 'Ubuntu 26.04',
      cryptoBackend: 'ring (AES-NI)',
    );
    final uri = Uri.parse(url);
    expect(uri.host, 'github.com');
    expect(uri.queryParameters['title'], '[linux] ');
    expect(uri.queryParameters['body'], contains('PeerBolt 0.0.1-dev'));
    expect(uri.queryParameters['body'], contains('Ubuntu 26.04'));
    expect(uri.queryParameters['body'], contains('ring (AES-NI)'));
  });
}
