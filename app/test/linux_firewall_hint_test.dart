// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/linux_firewall_helper.dart';

void main() {
  test('firewalld and ufw commands cover normative ports 41330-41349/tcp, 41318/udp, and mDNS', () {
    expect(LinuxFirewallHint.firewalld.command, contains('41330-41349/tcp'));
    expect(LinuxFirewallHint.firewalld.command, contains('41318/udp'));
    expect(LinuxFirewallHint.firewalld.command, contains('--add-service=mdns'));

    expect(LinuxFirewallHint.ufw.command, contains('41330:41349/tcp'));
    expect(LinuxFirewallHint.ufw.command, contains('41318/udp'));
    expect(LinuxFirewallHint.ufw.command, contains('5353/udp'));
  });

  test('detectPreferred selects firewalld or ufw based on installed binary', () {
    final fw = LinuxFirewallHint.detectPreferred(
      fileExists: (p) => p == '/usr/bin/firewall-cmd',
    );
    expect(fw.toolName, contains('firewalld'));

    final ufw = LinuxFirewallHint.detectPreferred(
      fileExists: (p) => p == '/usr/sbin/ufw',
    );
    expect(ufw.toolName, contains('UFW'));
  });
}
