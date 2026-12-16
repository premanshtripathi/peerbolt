// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/bridge_generated/models.dart';
import 'package:peerbolt/features/transfers/transfer_history_model.dart';

void main() {
  test('SessionCompletedEvent parses skipped_symlinks field', () {
    final evt = FfiEngineEvent.fromJson({
      'SessionCompleted': {
        'session': 7,
        'files': 12,
        'bytes': 4096,
        'skipped_symlinks': 3,
        'duration_ms': 250,
      },
    });
    expect(evt, isA<SessionCompletedEvent>());
    final completed = evt as SessionCompletedEvent;
    expect(completed.filesTransferred, 12);
    expect(completed.skippedSymlinks, 3);
  });

  test('TransferRecord persists and exports skippedSymlinks', () {
    final rec = TransferRecord(
      id: 'rec_1',
      session: 7,
      direction: TransferDirection.sent,
      status: TransferStatus.completed,
      peerName: 'Test Peer',
      fileNames: const ['folder'],
      fileCount: 12,
      bytesTransferred: 4096,
      totalBytes: 4096,
      durationMs: 250,
      avgSpeedMBps: 16.0,
      peakSpeedMBps: 20.0,
      timestamp: DateTime.utc(2026, 12, 10),
      skippedSymlinks: 4,
    );

    final json = rec.toJson();
    expect(json['skippedSymlinks'], 4);
    final anon = rec.toAnonymizedJson();
    expect(anon['skippedSymlinks'], 4);

    final roundTripped = TransferRecord.fromJson(json);
    expect(roundTripped.skippedSymlinks, 4);
  });
}
