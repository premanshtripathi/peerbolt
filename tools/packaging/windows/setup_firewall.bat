@echo off
REM PeerBolt Windows Firewall Configuration Script (§8.3 & Appendix C.4)
REM Requires administrative privileges. Adds scoped inbound rules for TCP 41330-41349 and UDP 5353, 41318.

setlocal
echo Configuring Windows Defender Firewall for PeerBolt...

set "PEERBOLT_EXE=%~dp0peerbolt.exe"
if not exist "%PEERBOLT_EXE%" if exist "C:\Program Files\PeerBolt\peerbolt.exe" (
  set "PEERBOLT_EXE=C:\Program Files\PeerBolt\peerbolt.exe"
)

netsh advfirewall firewall delete rule name="PeerBolt TCP" >nul 2>&1
netsh advfirewall firewall delete rule name="PeerBolt UDP" >nul 2>&1

if exist "%PEERBOLT_EXE%" (
  echo Binding firewall rules to "%PEERBOLT_EXE%"
  netsh advfirewall firewall add rule name="PeerBolt TCP" dir=in action=allow ^
    program="%PEERBOLT_EXE%" protocol=TCP localport=41330-41349 ^
    remoteip=LocalSubnet,169.254.0.0/16,fe80::/10 profile=any enable=yes || exit /b 1

  netsh advfirewall firewall add rule name="PeerBolt UDP" dir=in action=allow ^
    program="%PEERBOLT_EXE%" protocol=UDP localport=5353,41318 ^
    remoteip=LocalSubnet,169.254.0.0/16,fe80::/10 profile=any enable=yes || exit /b 1
) else (
  echo Adding port-scoped firewall rules for local and link-local networks...
  netsh advfirewall firewall add rule name="PeerBolt TCP" dir=in action=allow ^
    protocol=TCP localport=41330-41349 ^
    remoteip=LocalSubnet,169.254.0.0/16,fe80::/10 profile=any enable=yes || exit /b 1

  netsh advfirewall firewall add rule name="PeerBolt UDP" dir=in action=allow ^
    protocol=UDP localport=5353,41318 ^
    remoteip=LocalSubnet,169.254.0.0/16,fe80::/10 profile=any enable=yes || exit /b 1
)

echo Windows Firewall rules successfully configured.
