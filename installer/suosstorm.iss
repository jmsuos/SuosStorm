; Installatieprogramma van SuosStorm voor Windows (Inno Setup 6.3+)
;
; Bouwen (vanuit de hoofdmap, na het bouwen van dist\windows\SuosStorm.exe):
;   ISCC.exe /DAppVersion=1.0.0 /DAppVersionNum=1.0.0.0 installer\suosstorm.iss
;
; Installeert standaard per gebruiker in %LOCALAPPDATA%\Programs\SuosStorm (geen
; beheerdersrechten nodig). Wie in het eerste venster "voor alle gebruikers" kiest,
; krijgt een installatie in Program Files.

#ifndef AppVersion
  #define AppVersion "1.5.0"
#endif
#ifndef AppVersionNum
  #define AppVersionNum "1.5.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\windows"
#endif

[Setup]
; Wijzig AppId nooit: Windows herkent er updates en de verwijderaar aan.
AppId={{40648508-2C09-45F4-B2EF-CF0D6C25DF73}
AppName=SuosStorm
AppVersion={#AppVersion}
AppVerName=SuosStorm {#AppVersion}
AppPublisher=SuosStorm
AppCopyright=Copyright (C) 2026 jmsuos. MIT-licentie
AppPublisherURL=https://github.com/jmsuos/SuosStorm
AppSupportURL=https://github.com/jmsuos/SuosStorm/issues
AppUpdatesURL=https://github.com/jmsuos/SuosStorm/releases
VersionInfoVersion={#AppVersionNum}
VersionInfoProductName=SuosStorm
VersionInfoDescription=SuosStorm Setup
DefaultDirName={autopf}\SuosStorm
DefaultGroupName=SuosStorm
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline dialog
UsePreviousPrivileges=yes
OutputDir=..\dist\installer
OutputBaseFilename=SuosStorm-Setup-{#AppVersion}
SetupIconFile=suosstorm.ico
UninstallDisplayIcon={app}\SuosStorm.exe
UninstallDisplayName=SuosStorm
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no
ShowLanguageDialog=auto

[Languages]
Name: "dutch"; MessagesFile: "compiler:Languages\Dutch.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
dutch.OpenWith=Openen met SuosStorm toevoegen aan het menu van de Verkenner (mappen en bestanden)
english.OpenWith=Add "Open with SuosStorm" to the Explorer menu (folders and files)
dutch.OpenWithMenu=Openen met SuosStorm
english.OpenWithMenu=Open with SuosStorm
dutch.OtherTasks=Overig:
english.OtherTasks=Other:
dutch.RemoveData=Ook je SuosStorm-instellingen en lokale geschiedenis verwijderen?%n%nKies Nee om ze te bewaren voor een volgende installatie.
english.RemoveData=Also delete your SuosStorm settings and local history?%n%nChoose No to keep them for a later installation.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "openwith"; Description: "{cm:OpenWith}"; GroupDescription: "{cm:OtherTasks}"

[Files]
Source: "{#SourceDir}\SuosStorm.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\SuosStorm"; Filename: "{app}\SuosStorm.exe"; Comment: "Lichtgewicht code-IDE"
Name: "{autodesktop}\SuosStorm"; Filename: "{app}\SuosStorm.exe"; Tasks: desktopicon

[Registry]
; HKA = huidige gebruiker bij een installatie per gebruiker, anders alle gebruikers
Root: HKA; Subkey: "Software\Classes\Directory\shell\SuosStorm"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithMenu}"; Flags: uninsdeletekey; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\Directory\shell\SuosStorm"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\SuosStorm.exe"""; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\Directory\shell\SuosStorm\command"; ValueType: string; ValueName: ""; ValueData: """{app}\SuosStorm.exe"" ""%V"""; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\SuosStorm"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithMenu}"; Flags: uninsdeletekey; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\SuosStorm"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\SuosStorm.exe"""; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\SuosStorm\command"; ValueType: string; ValueName: ""; ValueData: """{app}\SuosStorm.exe"" ""%V"""; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\*\shell\SuosStorm"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithMenu}"; Flags: uninsdeletekey; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\*\shell\SuosStorm"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\SuosStorm.exe"""; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\*\shell\SuosStorm\command"; ValueType: string; ValueName: ""; ValueData: """{app}\SuosStorm.exe"" ""%1"""; Tasks: openwith

[Run]
Filename: "{app}\SuosStorm.exe"; Description: "{cm:LaunchProgram,SuosStorm}"; Flags: nowait postinstall skipifsilent
; Een update vanuit de app draait deze setup met /SILENT /UPDATE=1: start SuosStorm daarna opnieuw.
Filename: "{app}\SuosStorm.exe"; Parameters: "--na-update"; Flags: nowait runasoriginaluser; Check: IsAppUpdate

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM SuosStorm.exe"; Flags: runhidden; RunOnceId: "StopSuosStorm"

[Code]
function IsAppUpdate: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;

// Bij een update vanuit de app is SuosStorm al afgesloten; wacht tot het proces
// echt weg is voordat bestanden vervangen worden.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  if IsAppUpdate then
  begin
    Sleep(1500);
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM SuosStorm.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) then
  begin
    if MsgBox(CustomMessage('RemoveData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{userappdata}\SuosStorm'), True, True, True);
  end;
end;
