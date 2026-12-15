; Fleeting 流年 安装脚本（Inno Setup 6）
; 本地构建：iscc /DAppVersion=0.1.0 /DArch=x64 /DExePath=..\target\release\fleeting.exe fleeting.iss
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef Arch
  #define Arch "x64"
#endif
#ifndef ExePath
  #define ExePath "..\target\x86_64-pc-windows-msvc\release\fleeting.exe"
#endif

[Setup]
AppId={{B7A3C1D2-5E4F-4A6B-9C8D-0F1E2D3C4B5A}
AppName=Fleeting 流年
AppVersion={#AppVersion}
AppVerName=Fleeting 流年 {#AppVersion}
AppPublisher=Jgao
AppPublisherURL=https://github.com/Jgao1024/Fleeting
AppSupportURL=https://github.com/Jgao1024/Fleeting/issues
DefaultDirName={autopf}\Fleeting
DefaultGroupName=Fleeting 流年
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\fleeting.exe
SetupIconFile=..\crates\fleeting-app\assets\icon.ico
OutputDir=Output
OutputBaseFilename=Fleeting-Setup-{#AppVersion}-{#Arch}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
MinVersion=10.0
; 默认安装到当前用户目录，不需要管理员权限；用户也可以在向导里选择为所有用户安装。
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
#if Arch == "x64"
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif

[Languages]
Name: "chs"; MessagesFile: "ChineseSimplified.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加任务："; Flags: unchecked
Name: "autostart"; Description: "开机自动启动（在系统托盘静默运行）"; GroupDescription: "附加任务："; Flags: unchecked

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; DestName: "fleeting.exe"; Flags: ignoreversion
Source: "..\crates\fleeting-app\assets\fonts\OFL.txt"; DestDir: "{app}\licenses"; DestName: "NotoSansSC-OFL.txt"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; AppUserModelID 必须与程序里的 AUMID 一致，Windows 通知才会归属到本应用。
Name: "{autoprograms}\Fleeting 流年"; Filename: "{app}\fleeting.exe"; AppUserModelID: "Jgao.Fleeting.Liunian"
Name: "{autodesktop}\Fleeting 流年"; Filename: "{app}\fleeting.exe"; AppUserModelID: "Jgao.Fleeting.Liunian"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Fleeting"; ValueData: """{app}\fleeting.exe"" --autostart"; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\fleeting.exe"; Description: "立即运行 Fleeting 流年"; Flags: nowait postinstall skipifsilent

[Code]
procedure StopRunningApp();
var
  code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM fleeting.exe', '', SW_HIDE, ewWaitUntilTerminated, code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningApp();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  StopRunningApp();
  Result := True;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    // 清理程序运行时写入的开机自启与通知注册信息；用户数据（%APPDATA%\Fleeting）保留。
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Fleeting');
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\AppUserModelId\Jgao.Fleeting.Liunian');
  end;
end;
