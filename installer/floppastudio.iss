; Floppa Studio installer (Inno Setup 6). Built by build/build.ps1 in the cloud; never edit the version here,
; it comes from floppa.json via /DAppVersion. Installs per user (no admin prompt) into
; %LOCALAPPDATA%\Programs\FloppaStudio, where the in-app updater can write too.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\out"
#endif
#ifndef OutDir
  #define OutDir "..\dist"
#endif

[Setup]
AppId={{6F0B7C2E-4A51-4E8B-9D7A-F1005CA7D1A0}
AppName=Floppa Studio
AppVersion={#AppVersion}
AppVerName=Floppa Studio {#AppVersion}
AppPublisher=KianFloppa
AppPublisherURL=https://floppastudio.pages.dev/
AppSupportURL=https://floppastudio.pages.dev/contact/
AppUpdatesURL=https://floppastudio.pages.dev/download/
DefaultDirName={localappdata}\Programs\FloppaStudio
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir={#OutDir}
OutputBaseFilename=FloppaStudio-Setup
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\FloppaStudio.exe
UninstallDisplayName=Floppa Studio
; the 64-bit compressor process: the 32-bit compiler runs out of memory on 450 MB (first 0.4.2 build)
Compression=lzma2/max
SolidCompression=yes
LZMAUseSeparateProcess=x64
LZMANumBlockThreads=4
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
VersionInfoVersion={#AppVersion}
VersionInfoProductName=Floppa Studio
VersionInfoDescription=Floppa Studio setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Floppa Studio"; Filename: "{app}\FloppaStudio.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Floppa Studio"; Filename: "{app}\FloppaStudio.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\FloppaStudio.exe"; Description: "{cm:LaunchProgram,Floppa Studio}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; settings, scenes and profiles live in the app's own config folder; the uninstaller asks before removing them
Type: filesandordirs; Name: "{app}\config"; Check: RemoveSettings

[Code]
var
  KeepAsked, Remove: Boolean;

function RemoveSettings(): Boolean;
begin
  if not KeepAsked then
  begin
    KeepAsked := True;
    Remove := (not UninstallSilent) and
      (MsgBox('Also delete your Floppa Studio settings, scenes and profiles?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES);
  end;
  Result := Remove;
end;
