@echo off
REM SecureShare Windows Firewall Configuration Script (§8.3 & Appendix C.4)
REM Requires administrative privileges. Adds scoped inbound rules for TCP 53330 and UDP 5353, 53318.

echo Configuring Windows Defender Firewall for SecureShare...

netsh advfirewall firewall add rule name="SecureShare TCP" dir=in action=allow ^
  program="C:\Program Files\SecureShare\secureshare.exe" protocol=TCP localport=53330 ^
  remoteip=LocalSubnet,169.254.0.0/16,fe80::/10 profile=any enable=yes

netsh advfirewall firewall add rule name="SecureShare UDP" dir=in action=allow ^
  program="C:\Program Files\SecureShare\secureshare.exe" protocol=UDP localport=5353,53318 ^
  remoteip=LocalSubnet,169.254.0.0/16,fe80::/10 profile=any enable=yes

echo Windows Firewall rules successfully configured.

