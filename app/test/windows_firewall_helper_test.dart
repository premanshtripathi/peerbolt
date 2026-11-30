import 'dart:io';
import 'package:flutter_test/flutter_test.dart';
import 'package:secureshare/core/windows_firewall_helper.dart';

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
          'Rule Name: SecureShare\nEnabled: Yes\nDirection: In\nAction: Allow\n',
          '',
        ),
      );
      expect(status, WindowsFirewallStatus.allowed);
    });

    test('returns missing when netsh reports no rules match', () async {
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: true,
        runProcess: (exe, args) async => ProcessResult(
          1,
          1,
          'No rules match the specified criteria.\n',
          '',
        ),
      );
      expect(status, WindowsFirewallStatus.missing);
    });

    test('returns blocked when any rule is disabled or set to Block', () async {
      var call = 0;
      final status = await WindowsFirewallHelper.checkStatus(
        isWindowsOverride: true,
        runProcess: (exe, args) async {
          call++;
          if (call == 1) {
            return ProcessResult(
              1,
              0,
              'Enabled: Yes\nAction: Allow\n',
              '',
            );
          }
          return ProcessResult(
            1,
            0,
            'Enabled: No\nAction: Block\n',
            '',
          );
        },
      );
      expect(status, WindowsFirewallStatus.blocked);
    });

    test('manualNetshCommand includes all normative SecureShare ports', () {
      const cmd = WindowsFirewallHelper.manualNetshCommand;
      expect(cmd, contains('53330-53349'));
      expect(cmd, contains('53318'));
      expect(cmd, contains('5353'));
    });
  });
}
