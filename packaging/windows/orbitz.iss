#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif
#ifndef AppArch
  #define AppArch "x64"
#endif
#ifndef BinaryPath
  #define BinaryPath "..\..\target\release\orbitz.exe"
#endif
#ifndef OutputName
  #define OutputName "Orbitz-Setup-v" + AppVersion + "-win64"
#endif

[Setup]
AppId={{4C7E91A2-8D3B-4F62-9B14-2F8A61C9D031}
AppName=Orbitz
AppVersion={#AppVersion}
AppPublisher=SusantiYanto
AppPublisherURL=https://github.com/SusantiYanto/Orbitz
AppSupportURL=https://github.com/SusantiYanto/Orbitz/issues
DefaultDirName={autopf}\Orbitz
DefaultGroupName=Orbitz
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\..\dist
OutputBaseFilename={#OutputName}
SetupIconFile=..\..\assets\orbitz.ico
UninstallDisplayIcon={app}\orbitz.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
#if AppArch == "x64"
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#elif AppArch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "Start Orbitz automatically with Windows"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
Source: "{#BinaryPath}"; DestDir: "{app}"; DestName: "orbitz.exe"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Orbitz"; Filename: "{app}\orbitz.exe"; IconFilename: "{app}\orbitz.exe"
Name: "{group}\Orbitz Studio"; Filename: "{app}\orbitz.exe"; Parameters: "studio"; IconFilename: "{app}\orbitz.exe"
Name: "{group}\Uninstall Orbitz"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Orbitz"; Filename: "{app}\orbitz.exe"; Tasks: desktopicon; IconFilename: "{app}\orbitz.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Orbitz"; ValueData: """{app}\orbitz.exe"" --background"; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\orbitz.exe"; Description: "Launch Orbitz"; Flags: nowait postinstall skipifsilent
