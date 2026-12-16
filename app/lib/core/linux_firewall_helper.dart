// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:io';

/// One-line Linux firewall helper commands covering PeerBolt's normative
/// listener range (41330-41349/tcp), UDP discovery beacon (41318/udp), and mDNS (5353/udp) (#14).
class LinuxFirewallHint {
  final String toolName;
  final String command;

  const LinuxFirewallHint({
    required this.toolName,
    required this.command,
  });

  static const LinuxFirewallHint firewalld = LinuxFirewallHint(
    toolName: 'firewalld (Fedora / openSUSE / RHEL)',
    command:
        'sudo firewall-cmd --permanent --add-port=41330-41349/tcp --add-port=41318/udp --add-service=mdns && sudo firewall-cmd --reload',
  );

  static const LinuxFirewallHint ufw = LinuxFirewallHint(
    toolName: 'UFW (Ubuntu / Debian / Mint)',
    command:
        'sudo ufw allow 41330:41349/tcp && sudo ufw allow 41318/udp && sudo ufw allow 5353/udp',
  );

  /// Returns the preferred firewall command for this Linux host based on installed binaries,
  /// defaulting to `firewalld` first when neither or both are detected.
  static LinuxFirewallHint detectPreferred({
    bool Function(String path)? fileExists,
  }) {
    final exists = fileExists ?? (String p) => File(p).existsSync();
    final hasFirewalld = exists('/usr/bin/firewall-cmd') || exists('/bin/firewall-cmd');
    final hasUfw = exists('/usr/sbin/ufw') || exists('/sbin/ufw') || exists('/usr/bin/ufw');

    if (hasFirewalld) return firewalld;
    if (hasUfw) return ufw;
    return firewalld;
  }

  static List<LinuxFirewallHint> allHints() => const [firewalld, ufw];
}
