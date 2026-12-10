@echo off
REM Straight Send Windows Firewall Configuration Script (§8.3 & Appendix C.4)
REM Requires administrative privileges. Adds scoped inbound rules for TCP 41330-41349 and UDP 5353, 41318.

echo Configuring Windows Defender Firewall for Straight Send...

netsh advfirewall firewall add rule name="Straight Send TCP" dir=in action=allow ^
  program="C:\Program Files\Straight Send\straightsend.exe" protocol=TCP localport=41330-41349 ^
  remoteip=LocalSubnet,169.254.0.0/16,fe80::/10 profile=any enable=yes

netsh advfirewall firewall add rule name="Straight Send UDP" dir=in action=allow ^
  program="C:\Program Files\Straight Send\straightsend.exe" protocol=UDP localport=5353,41318 ^
  remoteip=LocalSubnet,169.254.0.0/16,fe80::/10 profile=any enable=yes

echo Windows Firewall rules successfully configured.
