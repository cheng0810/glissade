#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef AppIdentity
  #define AppIdentity "Glide.6E0C1F52-8D3B-4B7A-9A41-D25F7C60E913"
#endif

; Registry names are unique because uninstalling deletes them. Users see only "Glide".
#ifndef RegistryName
  #define RegistryName "Glide.6E0C1F52"
#endif
; Uninstalling deletes the saved settings here, so tests use a folder of their own.
#ifndef SettingsFolder
  #define SettingsFolder "{localappdata}\Glide"
#endif
#define ProgId RegistryName + ".Video"
; Not .ts and .mts: most files with those names are TypeScript, and Windows might offer Glide for them.
#dim Extensions[17] {"mkv", "mp4", "m4v", "webm", "mov", "avi", "wmv", "flv", "m2ts", "mpg", "mpeg", "asf", "rmvb", "rm", "3gp", "ogv", "vob"}
#define Capabilities "Software\" + RegistryName + "\Capabilities"

[Setup]
AppId={#AppIdentity}
AppName=Glide
AppVersion={#AppVersion}
VersionInfoVersion={#NumericVersion}
AppPublisher=Glide contributors
AppPublisherURL=https://github.com/cheng0810/glide
DefaultDirName={localappdata}\Programs\Glide
DefaultGroupName=Glide
DisableProgramGroupPage=yes
AllowNoIcons=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=Glide-{#AppVersion}-windows-x64-setup
SetupIconFile=..\assets\icons\app.ico
UninstallDisplayIcon={app}\glide.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no
ChangesAssociations=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesetraditional"; MessagesFile: "compiler:Languages\ChineseTraditional.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[UninstallDelete]
Type: files; Name: "{#SettingsFolder}\window.txt"
Type: files; Name: "{#SettingsFolder}\films.txt"
Type: files; Name: "{#SettingsFolder}\settings.txt"
Type: dirifempty; Name: "{#SettingsFolder}"

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Glide"; Filename: "{app}\glide.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Glide"; Filename: "{app}\glide.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
; Offers Glide in Open with and Default apps. Nothing here sets a default handler:
; the extensions' own default values and the user's UserChoice are never written.
Root: HKCU; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueData: "Glide"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\glide.exe,0"
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\glide.exe"" ""%1"""
Root: HKCU; Subkey: "Software\{#RegistryName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Glide"
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Video player"
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\glide.exe,0"
#define I
#sub RegisterExtension
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".{#Extensions[I]}"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "Software\Classes\.{#Extensions[I]}"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.{#Extensions[I]}\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
#endsub
#for {I = 0; I < DimOf(Extensions); I++} RegisterExtension
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#RegistryName}"; ValueData: "{#Capabilities}"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\glide.exe"; Description: "{cm:LaunchProgram,Glide}"; Flags: nowait postinstall skipifsilent unchecked
