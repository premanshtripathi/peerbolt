// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:io';
import 'package:flutter_test/flutter_test.dart';
import 'package:peerbolt/core/windows_firewall_helper.dart';

void main() {
  group('WindowsFirewallHelper', () {
    test('returns notApplicable on non-Windows platforms', () async {
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: false,
      );
      expect(status, WindowsFirewallStatus.notApplicable);
    });

    test('returns allowed when TCP and UDP rules are enabled and allow', () async {
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: true,
        runProcess: (exe, args) async => ProcessResult(
          1,
          0,
          'Rule Name: PeerBolt\nEnabled: Yes\nDirection: In\nAction: Allow\n',
          '',
        ),
      );
      expect(status, WindowsFirewallStatus.allowed);
    });

    test('returns allowed when port rules are missing but executable rule is allowed', () async {
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: true,
        executablePathOverride: r'D:\peerbolt\peerbolt.exe',
        runProcess: (exe, args) async {
          if (exe == 'netsh') {
            return ProcessResult(1, 1, 'No rules match the specified criteria.\n', '');
          }
          return ProcessResult(1, 0, 'ALLOWED\n', '');
        },
      );
      expect(status, WindowsFirewallStatus.allowed);
    });

    test('returns missing when port rules and executable rule are missing', () async {
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: true,
        executablePathOverride: r'D:\peerbolt\peerbolt.exe',
        runProcess: (exe, args) async {
          if (exe == 'netsh') {
            return ProcessResult(1, 1, 'No rules match the specified criteria.\n', '');
          }
          return ProcessResult(1, 0, 'MISSING\n', '');
        },
      );
      expect(status, WindowsFirewallStatus.missing);
    });

    test('returns blocked when any port rule is disabled or set to Block', () async {
      var call = 0;
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: true,
        runProcess: (exe, args) async {
          call++;
          if (call == 1) {
            return ProcessResult(1, 0, 'Enabled: Yes\nAction: Allow\n', '');
          }
          return ProcessResult(1, 0, 'Enabled: No\nAction: Block\n', '');
        },
      );
      expect(status, WindowsFirewallStatus.blocked);
    });

    test('returns blocked when executable rule explicitly blocks inbound traffic', () async {
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: true,
        executablePathOverride: r'D:\peerbolt\peerbolt.exe',
        runProcess: (exe, args) async {
          if (exe == 'netsh') {
            return ProcessResult(1, 1, 'No rules match the specified criteria.\n', '');
          }
          return ProcessResult(1, 0, 'BLOCKED\n', '');
        },
      );
      expect(status, WindowsFirewallStatus.blocked);
    });

    test('manualNetshCommand includes all normative ports, profile=any, link-local scopes, and avoids &&', () {
      const cmd = WindowsFirewallHelper.manualNetshCommand;
      expect(cmd, contains('41330-41349'));
      expect(cmd, contains('41318'));
      expect(cmd, contains('5353'));
      expect(cmd, contains('profile=any'));
      expect(cmd, contains('remoteip=LocalSubnet,169.254.0.0/16,fe80::/10'));
      expect(cmd, isNot(contains('&&')));
    });

    test('addFirewallRulesElevated invokes powershell with -EncodedCommand and scoped profile=any rules', () async {
      String? capturedExe;
      List<String>? capturedArgs;
      final ok = await WindowsFirewallHelper.addFirewallRulesElevated(
        isWindowsOverride: true,
        runProcess: (exe, args) async {
          capturedExe = exe;
          capturedArgs = args;
          return ProcessResult(1, 0, '', '');
        },
      );
      expect(ok, isTrue);
      expect(capturedExe, 'powershell');
      expect(capturedArgs, contains('-EncodedCommand'));

      String decodeUtf16LeBase64(String b64) {
        final raw = base64Decode(b64);
        final units = List<int>.generate(
          raw.length ~/ 2,
          (i) => raw[i * 2] | (raw[i * 2 + 1] << 8),
        );
        return String.fromCharCodes(units);
      }

      final launcher = decodeUtf16LeBase64(capturedArgs!.last);
      final match = RegExp(r'-EncodedCommand ([A-Za-z0-9+/=]+)').firstMatch(launcher);
      expect(match, isNotNull);
      final elevated = decodeUtf16LeBase64(match!.group(1)!);
      expect(elevated, contains('netsh advfirewall firewall delete rule name="${WindowsFirewallHelper.tcpRuleName}"'));
      expect(elevated, contains('profile=any'));
      expect(elevated, contains('remoteip=LocalSubnet,169.254.0.0/16,fe80::/10'));
    });

    test('checkStatus treats stale Domain,Private-only rules as missing so Public/direct-cable upgrades run', () async {
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: true,
        executablePathOverride: '',
        runProcess: (exe, args) async {
          return ProcessResult(
            0,
            0,
            'Rule Name: PeerBolt TCP (41330-41349)\nEnabled: Yes\nProfiles: Domain,Private\nAction: Allow\n',
            '',
          );
        },
      );
      expect(status, WindowsFirewallStatus.missing);
    });

    test('checkStatus reports blocked when an explicit exe Inbound Block rule overrides allowed port rules', () async {
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: true,
        executablePathOverride: r'C:\Users\test\peerbolt.exe',
        runProcess: (exe, args) async {
          if (exe == 'powershell') {
            return ProcessResult(0, 0, 'BLOCKED\n', '');
          }
          return ProcessResult(
            0,
            0,
            'Rule Name: PeerBolt TCP (41330-41349)\nEnabled: Yes\nProfiles: Domain,Private,Public\nAction: Allow\n',
            '',
          );
        },
      );
      expect(status, WindowsFirewallStatus.blocked);
    });

    test('addFirewallRulesElevated clears explicit Inbound Block rules for the current exe', () async {
      List<String>? capturedArgs;
      final ok = await WindowsFirewallHelper.addFirewallRulesElevated(
        isWindowsOverride: true,
        executablePathOverride: r'C:\Users\test\peerbolt.exe',
        runProcess: (exe, args) async {
          capturedArgs = args;
          return ProcessResult(0, 0, '', '');
        },
      );
      expect(ok, isTrue);

      String decodeUtf16LeBase64(String b64) {
        final raw = base64Decode(b64);
        final units = List<int>.generate(
          raw.length ~/ 2,
          (i) => raw[i * 2] | (raw[i * 2 + 1] << 8),
        );
        return String.fromCharCodes(units);
      }

      final launcher = decodeUtf16LeBase64(capturedArgs!.last);
      final match = RegExp(r'-EncodedCommand ([A-Za-z0-9+/=]+)').firstMatch(launcher);
      expect(match, isNotNull);
      final elevated = decodeUtf16LeBase64(match!.group(1)!);
      expect(elevated, contains('Remove-NetFirewallRule'));
      expect(elevated, contains(r'C:\Users\test\peerbolt.exe'));
    });
  });
}