import 'dart:io';

/// Result of checking Windows Defender Firewall rules for SecureShare (#13).
enum WindowsFirewallStatus {
  notApplicable,
  allowed,
  missing,
  blocked,
  unknown,
}

typedef FirewallProcessRunner = Future<ProcessResult> Function(
  String executable,
  List<String> arguments,
);

/// Windows Defender Firewall startup check and one-click/manual rule helper
/// covering SecureShare's normative ports:
/// - 53330-53349/tcp (transfer listener)
/// - 53318/udp (LAN discovery beacon)
/// - 5353/udp (mDNS discovery)
class WindowsFirewallHelper {
  static const String tcpRuleName = 'SecureShare TCP (53330-53349)';
  static const String udpDiscoveryRuleName = 'SecureShare UDP Discovery (53318)';
  static const String mdnsRuleName = 'SecureShare mDNS (5353)';

  /// Copyable elevated Command Prompt one-liner to allow all SecureShare ports.
  static const String manualNetshCommand =
      'netsh advfirewall firewall add rule name="$tcpRuleName" dir=in action=allow protocol=TCP localport=53330-53349 profile=private,domain && '
      'netsh advfirewall firewall add rule name="$udpDiscoveryRuleName" dir=in action=allow protocol=UDP localport=53318 profile=private,domain && '
      'netsh advfirewall firewall add rule name="$mdnsRuleName" dir=in action=allow protocol=UDP localport=5353 profile=private,domain';

  static Future<ProcessResult> _defaultRunner(
    String executable,
    List<String> arguments,
  ) {
    return Process.run(executable, arguments, runInShell: false);
  }

  /// Checks whether Windows Defender Firewall has enabled Allow rules for
  /// SecureShare's TCP listener and UDP discovery ports.
  static Future<WindowsFirewallStatus> checkStatus({
    FirewallProcessRunner? runProcess,
    bool? isWindowsOverride,
  }) async {
    final isWin = isWindowsOverride ?? Platform.isWindows;
    if (!isWin) return WindowsFirewallStatus.notApplicable;

    final runner = runProcess ?? _defaultRunner;
    try {
      final tcpRes = await runner('netsh', [
        'advfirewall',
        'firewall',
        'show',
        'rule',
        'name=$tcpRuleName',
      ]);
      final udpRes = await runner('netsh', [
        'advfirewall',
        'firewall',
        'show',
        'rule',
        'name=$udpDiscoveryRuleName',
      ]);

      final tcpStatus = _parseNetshShowOutput(tcpRes);
      final udpStatus = _parseNetshShowOutput(udpRes);

      if (tcpStatus == WindowsFirewallStatus.blocked ||
          udpStatus == WindowsFirewallStatus.blocked) {
        return WindowsFirewallStatus.blocked;
      }
      if (tcpStatus == WindowsFirewallStatus.allowed &&
          udpStatus == WindowsFirewallStatus.allowed) {
        return WindowsFirewallStatus.allowed;
      }
      if (tcpStatus == WindowsFirewallStatus.missing ||
          udpStatus == WindowsFirewallStatus.missing) {
        return WindowsFirewallStatus.missing;
      }
      return WindowsFirewallStatus.unknown;
    } catch (_) {
      return WindowsFirewallStatus.unknown;
    }
  }

  /// Parses `netsh advfirewall firewall show rule` output.
  static WindowsFirewallStatus _parseNetshShowOutput(ProcessResult result) {
    final stdoutText = (result.stdout ?? '').toString();
    final stderrText = (result.stderr ?? '').toString();
    final combined = '$stdoutText\n$stderrText'.toLowerCase();

    if (result.exitCode != 0) {
      if (combined.contains('no rules match')) {
        return WindowsFirewallStatus.missing;
      }
      return WindowsFirewallStatus.unknown;
    }

    final hasEnabledYes = RegExp(r'enabled\s*:\s*yes', caseSensitive: false)
        .hasMatch(stdoutText);
    final hasEnabledNo = RegExp(r'enabled\s*:\s*no', caseSensitive: false)
        .hasMatch(stdoutText);
    final hasActionAllow = RegExp(r'action\s*:\s*allow', caseSensitive: false)
        .hasMatch(stdoutText);
    final hasActionBlock = RegExp(r'action\s*:\s*block', caseSensitive: false)
        .hasMatch(stdoutText);

    if (hasActionBlock || (hasEnabledNo && !hasEnabledYes)) {
      return WindowsFirewallStatus.blocked;
    }
    if (hasEnabledYes && hasActionAllow) {
      return WindowsFirewallStatus.allowed;
    }
    return WindowsFirewallStatus.unknown;
  }

  /// Launches an elevated `cmd.exe` via PowerShell UAC prompt to add the
  /// inbound Windows Defender Firewall rules. Returns true if the elevated
  /// command exited with code 0.
  static Future<bool> addFirewallRulesElevated({
    FirewallProcessRunner? runProcess,
    bool? isWindowsOverride,
  }) async {
    final isWin = isWindowsOverride ?? Platform.isWindows;
    if (!isWin) return false;

    final runner = runProcess ?? _defaultRunner;
    final escapedCmd = manualNetshCommand.replaceAll('"', '\\"');
    try {
      final res = await runner('powershell', [
        '-NoProfile',
        '-NonInteractive',
        '-Command',
        'Start-Process cmd -Verb RunAs -Wait -ArgumentList "/c $escapedCmd"',
      ]);
      return res.exitCode == 0;
    } catch (_) {
      return false;
    }
  }
}
