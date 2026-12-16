// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/engine_controller.dart';

void main() {
  group('#36b Hotspot / Wi-Fi P2P label & Offer Mute', () {
    test('wifiDirectOrP2p displays clear Hotspot / Wi-Fi P2P label', () {
      expect(FfiLinkClass.wifiDirectOrP2p.displayName, 'Hotspot / Wi-Fi P2P');
      expect(FfiLinkClass.fromJson('WifiDirectOrP2p'), FfiLinkClass.wifiDirectOrP2p);
    });

    test('IncomingOfferEvent parses peer_id and produces stable muteKey', () {
      final evt = FfiEngineEvent.fromJson({
        'IncomingOffer': {
          'session': 7,
          'peer_id': 'AbCd1234',
          'peer_name': 'Hostel Mate Phone',
          'root_names': ['slides.pdf'],
          'bytes_est': 4096,
          'files_est': 1,
          'dirs_est': 0,
          'has_executables_hint': false,
        },
      });
      expect(evt, isA<IncomingOfferEvent>());
      final offer = evt as IncomingOfferEvent;
      expect(offer.peerId, 'AbCd1234');
      expect(offer.muteKey, 'id:abcd1234');

      const fallbackOffer = IncomingOfferEvent(
        session: 8,
        senderName: '  Campus Laptop  ',
        roots: ['a.txt'],
        totalBytes: 10,
        totalFiles: 1,
        isFinal: true,
        hasExecutables: false,
      );
      expect(fallbackOffer.muteKey, 'name:campus laptop');
    });
  });

  group('#35 AppSettings minimizeToTray', () {
    test('AppSettings carries minimizeToTray flag cleanly', () {
      const settings = AppSettings(
        deviceName: 'MSI Laptop',
        downloadDir: '/tmp/downloads',
        defaultDownloadDir: '/tmp/downloads',
        minimizeToTray: true,
      );
      expect(settings.minimizeToTray, isTrue);
    });
  });
}
