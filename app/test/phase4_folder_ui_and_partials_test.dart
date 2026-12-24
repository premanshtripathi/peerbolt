// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/features/transfers/partial_transfers_screen.dart';

void main() {
  group('Phase 4 #26: IncomingOfferEvent folder parsing', () {
    test('parses dirs_est and sets isFolderTransfer for nested folder offers', () {
      final evt = FfiEngineEvent.fromJson({
        'IncomingOffer': {
          'session': 7,
          'peer_name': 'Ubuntu Laptop',
          'root_names': ['VacationPhotos'],
          'files_est': 124,
          'dirs_est': 5,
          'bytes_est': 536870912,
          'has_executables_hint': false,
        },
      });
      expect(evt, isA<IncomingOfferEvent>());
      final offer = evt as IncomingOfferEvent;
      expect(offer.roots, ['VacationPhotos']);
      expect(offer.totalFiles, 124);
      expect(offer.totalDirs, 5);
      expect(offer.isFolderTransfer, isTrue);
      expect(offer.totalBytes, 536870912);
    });

    test('defaults totalDirs to 0 and isFolderTransfer to false for plain files', () {
      final evt = FfiEngineEvent.fromJson({
        'IncomingOffer': {
          'session': 8,
          'peer_name': 'Android Phone',
          'root_names': ['clip.mkv'],
          'files_est': 1,
          'bytes_est': 1048576,
        },
      });
      final offer = evt as IncomingOfferEvent;
      expect(offer.totalDirs, 0);
      expect(offer.isFolderTransfer, isFalse);
    });
  });

  group('Phase 4 #28: Folder-aware partial grouping', () {
    FfiPartialTransfer makePartial(String name, int bytes) => FfiPartialTransfer(
          fileKeyHex: 'deadbeef',
          fileName: name,
          partPath: '/tmp/dest/$name.pbpart',
          completedSegments: 1,
          totalSegments: 4,
          bytesTotal: bytes,
        );

    test('groups root and nested subdirectory partials cleanly with subtotals', () {
      final groups = groupPartialsByFolder([
        makePartial('Vacation/Day2/b.mp4', 200),
        makePartial('root_video.mkv', 500),
        makePartial('Vacation/Day1/a.mp4', 100),
        makePartial('Vacation/Day2/c.mp4', 300),
      ]);

      expect(groups.length, 3);
      expect(groups[0].isRoot, isTrue);
      expect(groups[0].items.map((e) => e.fileName), ['root_video.mkv']);
      expect(groups[0].totalBytes, 500);

      expect(groups[1].folderPath, 'Vacation/Day1');
      expect(groups[1].items.length, 1);
      expect(partialBaseName(groups[1].items.first.fileName), 'a.mp4');

      expect(groups[2].folderPath, 'Vacation/Day2');
      expect(groups[2].items.length, 2);
      expect(groups[2].totalBytes, 500);
    });

    test('normalizes Windows backslash separators in nested partial paths', () {
      expect(partialParentFolder(r'Albums\Trip\img.jpg'), 'Albums/Trip');
      expect(partialBaseName(r'Albums\Trip\img.jpg'), 'img.jpg');
      expect(partialParentFolder('single.bin'), '');
      expect(partialBaseName('single.bin'), 'single.bin');
    });
  });
}
