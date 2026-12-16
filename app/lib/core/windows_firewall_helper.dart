// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

/// Result of checking Windows Defender Firewall rules for PeerBolt (#13).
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
/// covering PeerBolt's normative ports:
/// - 41330-41349/tcp (transfer listener)
/// - 41318/udp (LAN discovery beacon)
/// - 5353/udp (mDNS discovery)
class WindowsFirewallHelper {
  static const String tcpRuleName = 'PeerBolt TCP (41330-41349)';
  static const String udpDiscoveryRuleName = 'PeerBolt UDP Discovery (41318)';
  static const String mdnsRuleName = 'PeerBolt mDNS (5353)';

  static const List<String> _ruleNames = [
    tcpRuleName,
    udpDiscoveryRuleName,
    mdnsRuleName,
  ];

  // Scope to local subnet and link-local ranges (APIPA 169.254.0.0/16 & fe80::/10)
  // across `profile=any` so routerless direct Ethernet cables (classified by Windows
  // as Public / Unidentified network) work out of the box alongside Private LANs.
  static const String _scopedRemoteIps = 'LocalSubnet,169.254.0.0/16,fe80::/10';

  static const List<String> _netshRuleCommands = [
    'netsh advfirewall firewall add rule name="$tcpRuleName" dir=in action=allow protocol=TCP localport=41330-41349 remoteip=$_scopedRemoteIps profile=any enable=yes',
    'netsh advfirewall firewall add rule name="$udpDiscoveryRuleName" dir=in action=allow protocol=UDP localport=41318 remoteip=$_scopedRemoteIps profile=any enable=yes',
    'netsh advfirewall firewall add rule name="$mdnsRuleName" dir=in action=allow protocol=UDP localport=5353 remoteip=$_scopedRemoteIps profile=any enable=yes',
  ];

  /// Copyable elevated prompt commands (newline-separated for PowerShell 5.1,
  /// PowerShell 7, and Command Prompt compatibility).
  static const String manualNetshCommand =
      'netsh advfirewall firewall add rule name="$tcpRuleName" dir=in action=allow protocol=TCP localport=41330-41349 remoteip=$_scopedRemoteIps profile=any enable=yes\n'
      'netsh advfirewall firewall add rule name="$udpDiscoveryRuleName" dir=in action=allow protocol=UDP localport=41318 remoteip=$_scopedRemoteIps profile=any enable=yes\n'
      'netsh advfirewall firewall add rule name="$mdnsRuleName" dir=in action=allow protocol=UDP localport=5353 remoteip=$_scopedRemoteIps profile=any enable=yes';

  static Future<ProcessResult> _defaultRunner(
    String executable,
    List<String> arguments,
  ) {
    return Process.run(executable, arguments, runInShell: false);
  }

  /// Encodes a PowerShell script as UTF-16LE Base64 for `-EncodedCommand`.
  static String encodePowerShellCommand(String script) {
    final units = script.codeUnits;
    final bytes = Uint8List(units.length * 2);
    for (var i = 0; i < units.length; i++) {
      bytes[i * 2] = units[i] & 0xFF;
      bytes[i * 2 + 1] = (units[i] >> 8) & 0xFF;
    }
    return base64Encode(bytes);
  }

  /// Checks whether Windows Defender Firewall has enabled inbound Allow rules
  /// for PeerBolt's ports or for the currently running executable.
  static Future<WindowsFirewallStatus> checkStatus({
    FirewallProcessRunner? runProcess,
    bool? isWindowsOverride,
    String? executablePathOverride,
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

      final exePath = executablePathOverride ?? Platform.resolvedExecutable;
      final appRuleStatus = await _checkExecutableRule(runner, exePath);
      if (appRuleStatus == WindowsFirewallStatus.blocked) {
        return WindowsFirewallStatus.blocked;
      }
      if (tcpStatus == WindowsFirewallStatus.allowed &&
          udpStatus == WindowsFirewallStatus.allowed) {
        return WindowsFirewallStatus.allowed;
      }
      if (appRuleStatus == WindowsFirewallStatus.allowed) {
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

  /// Checks whether Windows already has an enabled inbound Allow/Block rule
  /// bound to the current executable path on Private/Domain/Any profiles.
  static Future<WindowsFirewallStatus> _checkExecutableRule(
    FirewallProcessRunner runner,
    String exePath,
  ) async {
    if (exePath.trim().isEmpty) return WindowsFirewallStatus.unknown;

    final escapedPath = exePath.replaceAll("'", "''");
    final script =
        "\$exe = [Environment]::ExpandEnvironmentVariables('$escapedPath')\n"
        r"$rules = Get-NetFirewallApplicationFilter | Where-Object { $_.Program -and ([Environment]::ExpandEnvironmentVariables($_.Program) -ieq $exe) } | Get-NetFirewallRule | Where-Object { $_.Direction -eq 'Inbound' -and $_.Enabled -eq 'True' }"
        '\n'
        r"if ($rules | Where-Object { $_.Action -eq 'Block' }) { Write-Output 'BLOCKED' } "
        r"elseif ($rules | Where-Object { $_.Action -eq 'Allow' -and ($_.Profile -match 'Private|Domain|Any') }) { Write-Output 'ALLOWED' } "
        r"else { Write-Output 'MISSING' }";

    try {
      final res = await runner('powershell', [
        '-NoProfile',
        '-NonInteractive',
        '-EncodedCommand',
        encodePowerShellCommand(script),
      ]);
      if (res.exitCode != 0) return WindowsFirewallStatus.unknown;
      final out = (res.stdout ?? '').toString().trim().toUpperCase();
      if (out.contains('BLOCKED')) return WindowsFirewallStatus.blocked;
      if (out.contains('ALLOWED')) return WindowsFirewallStatus.allowed;
      if (out.contains('MISSING')) return WindowsFirewallStatus.missing;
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
      final profileMatch = RegExp(
        r'profiles?\s*:\s*([^\r\n]+)',
        caseSensitive: false,
      ).firstMatch(stdoutText);
      if (profileMatch != null &&
          !RegExp(r'\b(public|any)\b', caseSensitive: false)
              .hasMatch(profileMatch.group(1)!)) {
        return WindowsFirewallStatus.missing;
      }
      return WindowsFirewallStatus.allowed;
    }
    return WindowsFirewallStatus.unknown;
  }

  /// Launches an elevated PowerShell process via UAC using Base64-encoded
  /// commands to add the inbound Windows Defender Firewall rules.
  static Future<bool> addFirewallRulesElevated({
    FirewallProcessRunner? runProcess,
    bool? isWindowsOverride,
    String? executablePathOverride,
  }) async {
    final isWin = isWindowsOverride ?? Platform.isWindows;
    if (!isWin) return false;

    final runner = runProcess ?? _defaultRunner;
    final exePath = (executablePathOverride ?? Platform.resolvedExecutable).trim();
    final clearExeBlocks = exePath.isEmpty
        ? ''
        : "\$exe = [Environment]::ExpandEnvironmentVariables('${exePath.replaceAll("'", "''")}')\n"
            r"Get-NetFirewallApplicationFilter | Where-Object { $_.Program -and ([Environment]::ExpandEnvironmentVariables($_.Program) -ieq $exe) } | Get-NetFirewallRule | Where-Object { $_.Direction -eq 'Inbound' -and $_.Action -eq 'Block' } | Remove-NetFirewallRule -ErrorAction SilentlyContinue"
            '\n';
    final clearExisting = _ruleNames
        .map((n) => 'netsh advfirewall firewall delete rule name="$n" *>\$null')
        .join('\n');
    final addRules = _netshRuleCommands
        .map((cmd) => '$cmd\nif (\$LASTEXITCODE -ne 0) { exit \$LASTEXITCODE }')
        .join('\n');
    final elevatedBody = '$clearExeBlocks$clearExisting\n$addRules';
    final encodedBody = encodePowerShellCommand(elevatedBody);
    final launcherScript =
        "\$p = Start-Process -FilePath powershell.exe -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile -NonInteractive -EncodedCommand $encodedBody'\n"
        'exit \$p.ExitCode';

    try {
      final res = await runner('powershell', [
        '-NoProfile',
        '-NonInteractive',
        '-EncodedCommand',
        encodePowerShellCommand(launcherScript),
      ]);
      return res.exitCode == 0;
    } catch (_) {
      return false;
    }
  }
}