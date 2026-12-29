// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:io';

/// Pure Dart helpers for Phase 5 #34 (Quick Text / Clipboard Drop).
///
/// Uses a deterministic `.pbnote.txt` UTF-8 file convention over the existing
/// encrypted Noise session so no wire protocol changes are required and files
/// remain human-readable in Downloads if inspected later.
class QuickTextHelper {
  static const String fileSuffix = '.pbnote.txt';
  static const int inlineAutoPopupMaxBytes = 64 * 1024; // 64 KiB receiver auto-popup tier
  static const int maxBytes = 1024 * 1024; // 1 MiB tiered Quick Text cap

  static final RegExp _urlRegex = RegExp(
    r'https?://[^\s<>()\[\]{}"\x27]+',
    caseSensitive: false,
  );

  /// Returns true if a filename or path represents a Quick Text / Clipboard Drop note.
  static bool isQuickTextFilename(String nameOrPath) {
    final lower = nameOrPath.trim().toLowerCase();
    return lower.endsWith(fileSuffix);
  }

  /// Generates a clean filename for an outgoing Quick Text drop (`<= 64 KiB` auto-popup note).
  static String buildNoteFilename(DateTime now) {
    String two(int v) => v.toString().padLeft(2, '0');
    final stamp =
        '${now.year}${two(now.month)}${two(now.day)}_${two(now.hour)}${two(now.minute)}${two(now.second)}';
    return 'PeerBolt_Note_$stamp$fileSuffix';
  }

  /// Generates a tiered filename: `.pbnote.txt` for instant notes (`<= 64 KiB`),
  /// or `.txt` for longer text snippets (`64 KiB .. 1 MiB`) so they save cleanly
  /// in Downloads without opening an oversized popup sheet.
  static String buildTieredTextFilename(DateTime now, int byteLength) {
    if (byteLength <= inlineAutoPopupMaxBytes) {
      return buildNoteFilename(now);
    }
    String two(int v) => v.toString().padLeft(2, '0');
    final stamp =
        '${now.year}${two(now.month)}${two(now.day)}_${two(now.hour)}${two(now.minute)}${two(now.second)}';
    return 'PeerBolt_Text_$stamp.txt';
  }

  /// Extracts unique `http://` and `https://` URLs from received text, stripping trailing punctuation.
  static List<String> extractUrls(String text) {
    final seen = <String>{};
    final out = <String>[];
    for (final match in _urlRegex.allMatches(text)) {
      var candidate = match.group(0) ?? '';
      while (candidate.isNotEmpty &&
          RegExp(r'[.,;:!?)\]]').hasMatch(candidate[candidate.length - 1])) {
        candidate = candidate.substring(0, candidate.length - 1);
      }
      final uri = Uri.tryParse(candidate);
      if (uri != null &&
          (uri.scheme == 'http' || uri.scheme == 'https') &&
          uri.host.isNotEmpty &&
          seen.add(candidate)) {
        out.add(candidate);
      }
    }
    return out;
  }

  /// Validates outgoing text size against the 64 KiB UTF-8 cap.
  static int utf8ByteLength(String text) => utf8.encode(text).length;

  /// Materializes outgoing text into a temporary `.pbnote.txt` file ready for `engine.sendFiles`.
  static Future<String> writeTempQuickTextFile(String text) async {
    final trimmed = text.trim();
    if (trimmed.isEmpty) {
      throw ArgumentError('Quick text cannot be empty');
    }
    if (utf8ByteLength(trimmed) > maxBytes) {
      throw ArgumentError('Quick text exceeds 1 MB limit');
    }
    final dir = await Directory.systemTemp.createTemp('pb_quick_text_');
    final filename = buildNoteFilename(DateTime.now());
    final file = File('${dir.path}${Platform.pathSeparator}$filename');
    await file.writeAsString(trimmed, encoding: utf8, flush: true);
    return file.path;
  }

  static const Set<String> _clipboardImageExts = <String>{
    '.png',
    '.jpg',
    '.jpeg',
    '.webp',
    '.bmp',
    '.gif',
    '.heic',
    '.heif',
  };

  /// Returns true if a filename has a supported clipboard screenshot/image extension.
  static bool isClipboardImageFilename(String nameOrPath) {
    final lower = nameOrPath.trim().toLowerCase();
    for (final ext in _clipboardImageExts) {
      if (lower.endsWith(ext)) return true;
    }
    return false;
  }

  /// Copies an ephemeral staged clipboard file into [destDir] without overwriting existing files.
  static Future<String> saveStagedFileToDirectory({
    required String sourcePath,
    required String destDir,
    String? preferredFileName,
  }) async {
    final src = File(sourcePath);
    if (!await src.exists()) {
      throw FileSystemException('Staged clipboard file no longer exists', sourcePath);
    }
    final targetDir = Directory(destDir);
    if (!await targetDir.exists()) {
      await targetDir.create(recursive: true);
    }
    final rawName = (preferredFileName != null && preferredFileName.trim().isNotEmpty)
        ? preferredFileName.trim()
        : sourcePath.split(Platform.pathSeparator).last;
    final dotIdx = rawName.lastIndexOf('.');
    final stem = dotIdx > 0 ? rawName.substring(0, dotIdx) : rawName;
    final ext = dotIdx > 0 ? rawName.substring(dotIdx) : '';

    var candidate = File('$destDir${Platform.pathSeparator}$rawName');
    var suffix = 1;
    while (await candidate.exists()) {
      candidate = File('$destDir${Platform.pathSeparator}${stem}_$suffix$ext');
      suffix++;
    }
    await src.copy(candidate.path);
    return candidate.path;
  }

  /// Authoritative policy decision for auto-copying received clipboard text.
  ///
  /// When Rust emitted an explicit `auto_copy` verdict on auto-accept, that
  /// verdict is final. For manually accepted clipboard offers, auto-copy is
  /// permitted strictly when the sender is `Trusted` AND has
  /// `autoCopyClipboard == true`.
  static bool shouldAutoCopyReceivedClipboard({
    required bool? engineAutoCopyFlag,
    required bool isClipboardSession,
    required bool peerIsTrusted,
    required bool peerAutoCopyClipboard,
  }) {
    if (engineAutoCopyFlag != null) {
      return engineAutoCopyFlag;
    }
    return isClipboardSession && peerIsTrusted && peerAutoCopyClipboard;
  }

  /// Builds OS notification action buttons for a received text clipboard drop.
  /// Suppresses the redundant `Copy` button whenever the text was already
  /// auto-copied to the OS clipboard.
  static List<Map<String, String>> buildReceivedTextNotificationActions({
    required bool autoCopied,
    bool hasUrl = false,
    String copyLabel = 'Copy',
    String openLinkLabel = 'Open Link',
  }) {
    final actions = <Map<String, String>>[];
    if (!autoCopied) {
      actions.add({'id': 'copy', 'label': copyLabel});
    }
    if (hasUrl) {
      actions.add({'id': 'open_link', 'label': openLinkLabel});
    }
    return actions;
  }

  /// Builds OS notification title, body, and actions for a received clipboard
  /// image or non-text clipboard drop staged in `clipboard_pending/`.
  static ClipboardNotificationSpec buildReceivedClipboardMediaNotification(
    ReceivedClipboardMediaEvent media,
    String sizeLabel, {
    String? titleOverride,
    String? bodyOverride,
    bool alreadySaved = false,
    String copyLabel = 'Copy',
    String saveLabel = 'Save',
    String openLabel = 'Open',
  }) {
    final title = titleOverride ??
        (media.isImage
            ? (media.autoCopied
                ? 'Copied image from ${media.senderName}'
                : 'Clipboard image from ${media.senderName}')
            : 'Clipboard drop from ${media.senderName}');
    final body = bodyOverride ??
        (media.itemCount > 1
            ? '${media.itemCount} items · $sizeLabel'
            : '${media.fileName} · $sizeLabel');
    final actions = <Map<String, String>>[
      if (media.isImage && !media.autoCopied) {'id': 'copy_clip', 'label': copyLabel},
      if (!alreadySaved) {'id': 'save_clip', 'label': saveLabel},
      {'id': 'open_clip', 'label': openLabel},
    ];
    return ClipboardNotificationSpec(
      title: title,
      body: body,
      actions: actions,
    );
  }
}

/// Formatted OS notification content for received clipboard drops.
class ClipboardNotificationSpec {
  final String title;
  final String body;
  final List<Map<String, String>> actions;

  const ClipboardNotificationSpec({
    required this.title,
    required this.body,
    required this.actions,
  });
}

/// Payload emitted when a `.pbnote.txt` Quick Text drop completes on the receiver (#34).
class ReceivedQuickTextEvent {
  final int session;
  final String senderName;
  final String text;
  final List<String> urls;
  final String filePath;
  final bool autoCopied;

  const ReceivedQuickTextEvent({
    required this.session,
    required this.senderName,
    required this.text,
    required this.urls,
    required this.filePath,
    this.autoCopied = false,
  });

  String? get primaryUrl => urls.isNotEmpty ? urls.first : null;
}

/// Payload emitted when an ephemeral clipboard image/screenshot or non-text
/// clipboard drop completes in `clipboard_pending/`.
class ReceivedClipboardMediaEvent {
  final int session;
  final String senderName;
  final String fileName;
  final String filePath;
  final int sizeBytes;
  final bool isImage;
  final int itemCount;
  final bool autoCopied;

  const ReceivedClipboardMediaEvent({
    required this.session,
    required this.senderName,
    required this.fileName,
    required this.filePath,
    required this.sizeBytes,
    this.isImage = true,
    this.itemCount = 1,
    this.autoCopied = false,
  });

  ReceivedClipboardMediaEvent copyWith({
    String? filePath,
    bool? autoCopied,
  }) {
    return ReceivedClipboardMediaEvent(
      session: session,
      senderName: senderName,
      fileName: fileName,
      filePath: filePath ?? this.filePath,
      sizeBytes: sizeBytes,
      isImage: isImage,
      itemCount: itemCount,
      autoCopied: autoCopied ?? this.autoCopied,
    );
  }
}
