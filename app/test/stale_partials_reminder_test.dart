// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:io';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/core/engine_controller.dart';

void main() {
  test('fresh partial transfers within 7 days are not flagged', () async {
    final tmp = await Directory.systemTemp.createTemp('pb_stale_fresh_');
    try {
      final part = File('${tmp.path}/movie.mkv.pbpart');
      await part.writeAsBytes(List<int>.filled(64, 1));
      final now = DateTime.now();
      await part.setLastModified(now.subtract(const Duration(days: 2)));

      final summary = summarizeStalePartials(
        const [
          FfiPartialTransfer(
            fileKeyHex: 'aa',
            fileName: 'movie.mkv',
            partPath: 'movie.mkv.pbpart',
            completedSegments: 1,
            totalSegments: 4,
            bytesTotal: 1024 * 1024,
          ),
        ],
        tmp.path,
        now: now,
      );

      expect(summary.count, 0);
      expect(summary.totalBytes, 0);
      expect(part.existsSync(), isTrue);
    } finally {
      await tmp.delete(recursive: true);
    }
  });

  test('partials older than 7 days are counted without deleting files', () async {
    final tmp = await Directory.systemTemp.createTemp('pb_stale_old_');
    try {
      final nested = Directory('${tmp.path}/album');
      await nested.create(recursive: true);
      final oldPart = File('${nested.path}/clip.mp4.pbpart');
      await oldPart.writeAsBytes(List<int>.filled(128, 2));
      final now = DateTime.now();
      await oldPart.setLastModified(now.subtract(const Duration(days: 9)));

      final summary = summarizeStalePartials(
        const [
          FfiPartialTransfer(
            fileKeyHex: 'bb',
            fileName: 'clip.mp4',
            partPath: 'album/clip.mp4.pbpart',
            completedSegments: 2,
            totalSegments: 8,
            bytesTotal: 5 * 1024 * 1024,
          ),
        ],
        tmp.path,
        now: now,
      );

      expect(summary.count, 1);
      expect(summary.totalBytes, 5 * 1024 * 1024);
      expect(oldPart.existsSync(), isTrue);
    } finally {
      await tmp.delete(recursive: true);
    }
  });

  test('empty inputs and missing files degrade safely', () {
    final summary = summarizeStalePartials(
      const [
        FfiPartialTransfer(
          fileKeyHex: 'cc',
          fileName: 'missing.bin',
          partPath: 'missing.bin.pbpart',
          completedSegments: 0,
          totalSegments: 1,
          bytesTotal: 4096,
        ),
      ],
      '/nonexistent_peerbolt_dir_test',
    );
    expect(summary.count, 0);
    expect(summary.totalBytes, 0);
  });
}
