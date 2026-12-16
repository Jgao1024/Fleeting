#ifndef MyAppVersion
  #define MyAppVersion "0.1.2"
#endif
#define MyAppName "Fleeting"
#define MyAppPublisher "Jgao1024"
#define MyAppURL "https://github.com/Jgao1024/Fleeting"

[Setup]
AppId={{a27f54d1-aee8-4e3f-8d86-1bf310f6b605}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
DefaultDirName={localappdata}\Programs\Fleeting
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\..\..\release-artifacts
OutputBaseFilename=Fleeting-Setup-{#MyAppVersion}
SetupIconFile=..\frontend\Assets\fleeting.ico
UninstallDisplayIcon={app}\Fleeting.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional tasks:"; Flags: unchecked

[Files]
Source: "..\..\..\publish-out\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\Fleeting.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\Fleeting.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Fleeting.exe"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent
