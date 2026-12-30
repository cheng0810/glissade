#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef AppIdentity
  #define AppIdentity "Glissade.6E0C1F52-8D3B-4B7A-9A41-D25F7C60E913"
#endif

; Registry names are unique because uninstalling deletes them. Users see only "Glissade".
#ifndef RegistryName
  #define RegistryName "Glissade.6E0C1F52"
#endif
; Uninstalling deletes the saved settings here, so tests use a folder of their own.
#ifndef SettingsFolder
  #define SettingsFolder "{localappdata}\Glissade"
#endif
; Tests pack faster.
#ifndef GroupName
  #define GroupName "Glissade"
#endif
#ifndef Packing
  #define Packing "lzma2"
#endif
#define ProgId RegistryName + ".Video"
; All that Glissade plays. TypeScript also uses .ts and .mts, but this only offers Glissade for them.
#dim Extensions[19] {"mkv", "mp4", "m4v", "webm", "mov", "avi", "wmv", "flv", "ts", "m2ts", "mpg", "mpeg", "mts", "asf", "rmvb", "rm", "3gp", "ogv", "vob"}
#define Capabilities "Software\" + RegistryName + "\Capabilities"

[Setup]
AppId={#AppIdentity}
AppName=Glissade
AppVersion={#AppVersion}
VersionInfoVersion={#NumericVersion}
AppPublisher=Glissade contributors
AppPublisherURL=https://github.com/cheng0810/glissade
DefaultDirName={localappdata}\Programs\Glissade
DefaultGroupName={#GroupName}
DisableProgramGroupPage=yes
AllowNoIcons=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=Glissade-{#AppVersion}-windows-x64-setup
SetupIconFile=..\assets\icons\app.ico
UninstallDisplayIcon={app}\glissade.exe
Compression={#Packing}
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no
ChangesAssociations=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesetraditional"; MessagesFile: "compiler:Languages\ChineseTraditional.isl"

[CustomMessages]
english.GlissadeIsOpen=Glissade is open. Close it, then try again.
chinesetraditional.GlissadeIsOpen=Glissade 還開著，請先關閉再試一次。

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[UninstallDelete]
Type: files; Name: "{#SettingsFolder}\window.txt"
Type: files; Name: "{#SettingsFolder}\mini.txt"
Type: files; Name: "{#SettingsFolder}\playlist.txt"
Type: files; Name: "{#SettingsFolder}\films.txt"
Type: files; Name: "{#SettingsFolder}\settings.txt"
Type: filesandordirs; Name: "{#SettingsFolder}\update"
Type: dirifempty; Name: "{#SettingsFolder}"

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Glissade"; Filename: "{app}\glissade.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Glissade"; Filename: "{app}\glissade.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
; Offers Glissade in Open with and Default apps. Nothing here sets a default handler:
; the extensions' own default values and the user's UserChoice are never written.
Root: HKCU; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueData: "Glissade"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\glissade.exe,0"
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\glissade.exe"" ""%1"""
Root: HKCU; Subkey: "Software\{#RegistryName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Glissade"
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Video player"
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\glissade.exe,0"
#define I
#sub RegisterExtension
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".{#Extensions[I]}"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "Software\Classes\.{#Extensions[I]}"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.{#Extensions[I]}\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
#endsub
#for {I = 0; I < DimOf(Extensions); I++} RegisterExtension
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#RegistryName}"; ValueData: "{#Capabilities}"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\glissade.exe"; Description: "{cm:LaunchProgram,Glissade}"; Flags: nowait postinstall skipifsilent unchecked
; After an update that Glissade started with its own button.
Filename: "{app}\glissade.exe"; Flags: nowait; Check: OpenAgain(False)
Filename: "{app}\glissade.exe"; Parameters: """{param:film}"""; Flags: nowait; Check: OpenAgain(True)

[Code]
function OpenAgain(WithFilm: Boolean): Boolean;
begin
  Result := (ExpandConstant('{param:again|0}') = '1') and ((ExpandConstant('{param:film|}') <> '') = WithFilm);
end;

{ A program that runs cannot be written to. }
function IsOpen(Name: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := False;
  if FileExists(Name) then
    try
      Stream := TFileStream.Create(Name, fmOpenReadWrite or fmShareExclusive);
      Stream.Free;
    except
      Result := True;
    end;
end;

{ Glissade is still closing when it starts its own update. Otherwise nothing is changed. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Tries: Integer;
begin
  Tries := 0;
  while IsOpen(ExpandConstant('{app}\glissade.exe')) and (Tries < 50) do
  begin
    Sleep(200);
    Tries := Tries + 1;
  end;
  if IsOpen(ExpandConstant('{app}\glissade.exe')) then
    Result := ExpandConstant('{cm:GlissadeIsOpen}');
end;
