import 'dart:io';
import 'package:flutter_test/flutter_test.dart';
import 'package:secureshare/core/quick_text_helper.dart';

void main() {
  group('#34 QuickTextHelper', () {
    test('detects .stnote.txt filenames case-insensitively', () {
      expect(QuickTextHelper.isQuickTextFilename('StraightSend_Note_20261203_153000.stnote.txt'), isTrue);
      expect(QuickTextHelper.isQuickTextFilename('/tmp/NOTE.STNOTE.TXT'), isTrue);
      expect(QuickTextHelper.isQuickTextFilename('readme.txt'), isFalse);
      expect(QuickTextHelper.isQuickTextFilename('archive.zip'), isFalse);
    });

    test('builds deterministic .stnote.txt filenames', () {
      final name = QuickTextHelper.buildNoteFilename(DateTime(2026, 12, 3, 9, 5, 7));
      expect(name, 'StraightSend_Note_20261203_090507.stnote.txt');
      expect(QuickTextHelper.isQuickTextFilename(name), isTrue);
    });

    test('extracts http/https URLs cleanly and trims trailing punctuation', () {
      final urls = QuickTextHelper.extractUrls(
        'Check https://example.com/docs, and http://192.168.1.10:8080/test?a=1! Duplicate https://example.com/docs.',
      );
      expect(urls, [
        'https://example.com/docs',
        'http://192.168.1.10:8080/test?a=1',
      ]);

      expect(QuickTextHelper.extractUrls('Just plain text without any links'), isEmpty);
      expect(QuickTextHelper.extractUrls('Ignore javascript:alert(1) and file:///etc/passwd'), isEmpty);
    });

    test('writes temp quick-text file and enforces 64 KiB cap', () async {
      final path = await QuickTextHelper.writeTempQuickTextFile('Hello SecureShare!');
      final file = File(path);
      expect(await file.exists(), isTrue);
      expect(QuickTextHelper.isQuickTextFilename(path), isTrue);
      expect(await file.readAsString(), 'Hello SecureShare!');
      await file.parent.delete(recursive: true);

      final oversized = 'a' * (QuickTextHelper.maxBytes + 1);
      expect(
        () => QuickTextHelper.writeTempQuickTextFile(oversized),
        throwsA(isA<ArgumentError>()),
      );
    });
  });
}
