; PeerBolt Self-Contained Windows Installer (Inno Setup 6.3+, supports x64 & arm64)
; Build examples:
;   x64:   ISCC.exe /DAppVersion="0.1.0" /DAppNumericVersion="0.1.0.0" /DArchMode="x64compatible" /DOutputBaseName="peerbolt-windows-x64-setup" ...
;   arm64: ISCC.exe /DAppVersion="0.1.0" /DAppNumericVersion="0.1.0.0" /DArchMode="arm64"         /DOutputBaseName="peerbolt-windows-arm64-setup" ...

#ifndef AppVersion
  #define AppVersion "0.0.1-dev"
#endif
#ifndef AppNumericVersion
  #define AppNumericVersion "0.0.1.0"
#endif
#ifndef ArchMode
  #define ArchMode "x64compatible"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\..\release-artifacts\peerbolt-windows-x64"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\..\release-artifacts"
#endif
#ifndef OutputBaseName
  #define OutputBaseName "peerbolt-windows-x64-setup"
#endif

[Setup]
AppId={{7B2E6E2E-6E8A-4D7E-A7E5-5C8C6A2E9B11}
AppName=PeerBolt
AppVersion={#AppVersion}
AppVerName=PeerBolt {#AppVersion}
AppPublisher=Premansh Tripathi
AppPublisherURL=https://peerbolt.premansh.in
VersionInfoVersion={#AppNumericVersion}
VersionInfoProductName=PeerBolt
VersionInfoDescription=PeerBolt Encrypted Local P2P File Transfer
DefaultDirName={autopf}\PeerBolt
DefaultGroupName=PeerBolt
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed={#ArchMode}
ArchitecturesInstallIn64BitMode={#ArchMode}
DisableProgramGroupPage=yes
LicenseFile=..\..\..\LICENSE
SetupIconFile=..\..\..\app\windows\runner\resources\app_icon.ico
UninstallDisplayIcon={app}\peerbolt.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\PeerBolt"; Filename: "{app}\peerbolt.exe"
Name: "{autodesktop}\PeerBolt"; Filename: "{app}\peerbolt.exe"; Tasks: desktopicon

[Registry]
; Register peerbolt:// URI handler (HKLM on admin install, HKCU on per-user install)
Root: HKA; Subkey: "Software\Classes\peerbolt"; ValueType: string; ValueName: ""; ValueData: "URL:PeerBolt Transfer Protocol"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\peerbolt"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\peerbolt\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\peerbolt.exe"",0"
Root: HKA; Subkey: "Software\Classes\peerbolt\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\peerbolt.exe"" ""%1"""

[Run]
; Configure scoped LAN firewall rules automatically when installed with admin privileges
Filename: "{cmd}"; Parameters: "/c """"{app}\setup_firewall.bat"""""; StatusMsg: "Configuring Windows Defender Firewall for local PeerBolt discovery..."; Flags: runhidden waituntilterminated; Check: IsAdminInstallMode
Filename: "{app}\peerbolt.exe"; Description: "Launch PeerBolt"; Flags: nowait postinstall skipifsilent
