; Inno Setup script for Soundcrate on Windows. Saved as UTF-8 with a BOM for the accented messages.
; Build: iscc /DAppVersion=1.2.3 /DBinDir=<folder with soundcrate-desktop.exe> /DOutDir=<out> soundcrate.iss
; The pictures come from scripts/make-installer-art.py.

#ifndef AppVersion
  #error AppVersion is required, for example /DAppVersion=1.2.3
#endif
#ifndef BinDir
  #define BinDir "..\..\target\release"
#endif
#ifndef OutDir
  #define OutDir "..\..\build"
#endif

[Setup]
AppId={{287E6C30-1FEB-4C77-9AE4-5FA62FB00531}
AppName=Soundcrate
AppVersion={#AppVersion}
AppVerName=Soundcrate {#AppVersion}
AppPublisher=Hugo Masuk
AppPublisherURL=https://github.com/muchhugo/soundcrate
AppSupportURL=https://github.com/muchhugo/soundcrate/issues
AppUpdatesURL=https://github.com/muchhugo/soundcrate/releases
AppCopyright=Copyright © 2026 Hugo Masuk and Soundcrate contributors. MIT License.
AppComments=Browses and organises your own sample library.
VersionInfoVersion={#AppVersion}
VersionInfoTextVersion={#AppVersion}
VersionInfoProductName=Soundcrate
VersionInfoProductVersion={#AppVersion}
VersionInfoProductTextVersion={#AppVersion}
VersionInfoCompany=Hugo Masuk
VersionInfoCopyright=Copyright © 2026 Hugo Masuk and Soundcrate contributors. MIT License.
VersionInfoDescription=Soundcrate Setup
DefaultDirName={autopf}\Soundcrate
DefaultGroupName=Soundcrate
DisableProgramGroupPage=yes
; Installs for the current user unless they choose all users, so no admin prompt by default.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
WizardImageFile=wizard-100.bmp,wizard-150.bmp,wizard-200.bmp
WizardSmallImageFile=wizard-small-100.bmp,wizard-small-150.bmp,wizard-small-200.bmp
SetupIconFile=..\..\assets\icons\soundcrate.ico
UninstallDisplayIcon={app}\Soundcrate.exe
UninstallDisplayName=Soundcrate
LicenseFile=..\..\LICENSE
OutputDir={#OutDir}
OutputBaseFilename=Soundcrate-{#AppVersion}-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.ShortcutsGroup=Shortcuts:
ptbr.ShortcutsGroup=Atalhos:
es.ShortcutsGroup=Accesos directos:
en.StartMenuShortcut=Add Soundcrate to the Start menu
ptbr.StartMenuShortcut=Colocar o Soundcrate no menu Iniciar
es.StartMenuShortcut=Añadir Soundcrate al menú Inicio
en.DesktopShortcut=Create a desktop shortcut
ptbr.DesktopShortcut=Criar atalho na área de trabalho
es.DesktopShortcut=Crear un acceso directo en el escritorio
en.RemoveData=Also remove your Soundcrate library (labels, favorites, collections) and the downloaded AI model? Your sample files are not touched.
ptbr.RemoveData=Apagar também a sua biblioteca do Soundcrate (rótulos, favoritos, coleções) e o modelo de IA baixado? Os seus arquivos de samples não são mexidos.
es.RemoveData=¿Borrar también tu biblioteca de Soundcrate (etiquetas, favoritos, colecciones) y el modelo de IA descargado? Tus archivos de samples no se tocan.

[Tasks]
Name: "startmenuicon"; Description: "{cm:StartMenuShortcut}"; GroupDescription: "{cm:ShortcutsGroup}"
Name: "desktopicon"; Description: "{cm:DesktopShortcut}"; GroupDescription: "{cm:ShortcutsGroup}"; Flags: unchecked

[Files]
Source: "{#BinDir}\soundcrate-desktop.exe"; DestDir: "{app}"; DestName: "Soundcrate.exe"; Flags: ignoreversion
; ONNX Runtime is linked in, but any DLL the build copied next to the program goes along.
Source: "{#BinDir}\*.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\..\assets\fonts\OFL.txt"; DestDir: "{app}"; DestName: "FONT-LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Soundcrate"; Filename: "{app}\Soundcrate.exe"; AppUserModelID: "Soundcrate.Soundcrate"; Tasks: startmenuicon
Name: "{autodesktop}\Soundcrate"; Filename: "{app}\Soundcrate.exe"; Tasks: desktopicon

[Run]
; Opens as the person who started setup, never with the administrator rights setup may have.
Filename: "{app}\Soundcrate.exe"; Description: "{cm:LaunchProgram,Soundcrate}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
{ The library and the AI model (about 780 MB) live in the user's AppData\Roaming\Soundcrate.
  They go only when the user says so. Sample files are never touched. }
function IsPlainPath(const Path: String; IsDirectory: Boolean): Boolean;
var
  Entry: TFindRec;
begin
  Result := False;
  if FindFirst(Path, Entry) then
  begin
    try
      Result := ((Entry.Attributes and FILE_ATTRIBUTE_REPARSE_POINT) = 0) and
        (((Entry.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0) = IsDirectory);
    finally
      FindClose(Entry);
    end;
  end;
end;

procedure RemoveSoundcrateFile(const Path: String);
begin
  if IsPlainPath(Path, False) then
    DeleteFile(Path);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir, ModelDir: String;
begin
  if (CurUninstallStep <> usPostUninstall) or UninstallSilent then
    Exit;
  DataDir := ExpandConstant('{userappdata}\Soundcrate');
  if not IsPlainPath(DataDir, True) then
    Exit;
  if MsgBox(CustomMessage('RemoveData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) <> IDYES then
    Exit;
  { Only delete known app data; unrelated files can share these folders. }
  if not IsPlainPath(DataDir, True) then
    Exit;
  RemoveSoundcrateFile(DataDir + '\library.db');
  RemoveSoundcrateFile(DataDir + '\library.db-wal');
  RemoveSoundcrateFile(DataDir + '\library.db-shm');
  RemoveSoundcrateFile(DataDir + '\library.db-journal');
  ModelDir := DataDir + '\models';
  if IsPlainPath(ModelDir, True) then
  begin
    RemoveSoundcrateFile(ModelDir + '\clap_audio.onnx');
    RemoveSoundcrateFile(ModelDir + '\clap_text.onnx');
    RemoveSoundcrateFile(ModelDir + '\tokenizer.json');
    RemoveDir(ModelDir);
  end;
  RemoveDir(DataDir);
end;
