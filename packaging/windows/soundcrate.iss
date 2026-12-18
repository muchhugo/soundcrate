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
en.RemoveData=Also delete everything in your Soundcrate data folder (%APPDATA%\Soundcrate), including labels, favorites, collections, pack covers and the downloaded AI model? Files outside this folder are not removed.
ptbr.RemoveData=Apagar também todo o conteúdo da pasta de dados do Soundcrate (%APPDATA%\Soundcrate), incluindo rótulos, favoritos, coleções, capas dos packs e o modelo de IA baixado? Arquivos fora dessa pasta não serão apagados.
es.RemoveData=¿Borrar también todo el contenido de la carpeta de datos de Soundcrate (%APPDATA%\Soundcrate), incluidas las etiquetas, los favoritos, las colecciones, las portadas de los packs y el modelo de IA descargado? No se borrarán archivos fuera de esta carpeta.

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
{ Only the default per-user data directory may be removed, and only by opt-in. }
function IsPlainDirectory(const Path: String): Boolean;
var
  Entry: TFindRec;
begin
  Result := False;
  if FindFirst(Path, Entry) then
  begin
    try
      Result := ((Entry.Attributes and FILE_ATTRIBUTE_REPARSE_POINT) = 0) and
        ((Entry.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0);
    finally
      FindClose(Entry);
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if (CurUninstallStep <> usPostUninstall) or UninstallSilent then
    Exit;
  DataDir := ExpandConstant('{userappdata}\Soundcrate');
  if not IsPlainDirectory(DataDir) then
    Exit;
  if MsgBox(CustomMessage('RemoveData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) <> IDYES then
    Exit;
  if not IsPlainDirectory(DataDir) then
    Exit;
  { Inno Setup removes directory reparse points without descending into them. }
  if not DelTree(DataDir, True, True, True) then
    Log('Could not completely remove the Soundcrate data folder: ' + DataDir);
end;
