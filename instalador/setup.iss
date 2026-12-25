; Compilar con:  ISCC.exe instalador\setup.iss  (después de cargo build --release)
#define Nombre "Ejekat"
#define Version "1.3.0"
#define Exe "ejekat.exe"

[Setup]
AppId={{6F1C5B0E-2E0B-4B7C-9A53-8741D15DC0A1}
AppName={#Nombre}
AppVersion={#Version}
AppVerName={#Nombre} {#Version}
DefaultDirName={autopf}\Ejekat
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
WizardStyle=modern dynamic
SetupIconFile=app.ico
UninstallDisplayIcon={app}\{#Exe}
CloseApplications=no
OutputDir=salida
OutputBaseFilename=Ejekat-Setup-{#Version}
Compression=lzma2
SolidCompression=yes

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "escritorio"; Description: "{cm:CreateDesktopIcon}"
Name: "inicio"; Description: "Iniciar Ejekat con Windows, oculto en la bandeja"

[Files]
Source: "..\target\release\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\modulos\COPYING-PawnIO.Modules.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "PawnIO_setup.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall; Check: FaltaPawnIO

[Icons]
Name: "{autoprograms}\{#Nombre}"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\{#Nombre}"; Filename: "{app}\{#Exe}"; Tasks: escritorio

[Run]
Filename: "{tmp}\PawnIO_setup.exe"; Parameters: "-install -silent"; StatusMsg: "Instalando el controlador PawnIO..."; Check: FaltaPawnIO
Filename: "{app}\{#Exe}"; Parameters: "--inicio si"; StatusMsg: "Configurando el inicio con Windows..."; Tasks: inicio
Filename: "{app}\{#Exe}"; Parameters: "--inicio no"; Tasks: not inicio
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,{#Nombre}}"; Flags: nowait postinstall skipifsilent runascurrentuser

[UninstallRun]
Filename: "{app}\{#Exe}"; Parameters: "--inicio no"; RunOnceId: "QuitarInicio"

[Code]
{ Cierra Ejekat si está abierto; así los ventiladores vuelven antes a automático. }
function CerrarEjekat: Boolean;
var
  Codigo: Integer;
  Ruta: String;
begin
  Ruta := ExpandConstant('{app}\{#Exe}');
  Result := not FileExists(Ruta) or (Exec(Ruta, '--salir', '', SW_HIDE, ewWaitUntilTerminated, Codigo) and (Codigo = 0));
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not CerrarEjekat then
    Result := 'No se pudo cerrar Ejekat. Ciérralo desde su icono en la bandeja y vuelve a intentarlo.';
end;

function InitializeUninstall: Boolean;
begin
  Result := CerrarEjekat;
  if not Result then
    SuppressibleMsgBox('No se pudo cerrar Ejekat. Ciérralo desde su icono en la bandeja y vuelve a intentarlo.', mbError, MB_OK, IDOK);
end;

function FaltaPawnIO: Boolean;
begin
  Result := not FileExists(ExpandConstant('{commonpf64}\PawnIO\PawnIOLib.dll'));
end;

function InitializeSetup: Boolean;
var
  Placa: String;
begin
  Placa := '';
  RegQueryStringValue(HKLM, 'HARDWARE\DESCRIPTION\System\BIOS', 'BaseBoardProduct', Placa);
  Result := Trim(Placa) = '8741';
  if not Result then
    SuppressibleMsgBox('Este programa solo es compatible con la HP Pavilion Gaming 15-dk1xxx (placa 8741). Placa detectada: ' + Placa, mbCriticalError, MB_OK, IDOK);
end;
