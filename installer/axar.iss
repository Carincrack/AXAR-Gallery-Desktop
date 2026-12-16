; Instalador de AXAR Gallery Desktop (Inno Setup 7).
; Compilar:  ISCC.exe /DVersion=0.1.0 /DExe="ruta\axar-gallery-desktop.exe" installer\axar.iss
; NO lleva ninguna credencial: el acceso a ImageKit se configura dentro de la app y vive
; en el Administrador de credenciales de Windows (sobrevive a actualizar y desinstalar,
; salvo que quien desinstala pida borrarlo).

#ifndef Version
  #define Version "0.1.0"
#endif
#ifndef Exe
  #define Exe "..\dist\axar-gallery-desktop.exe"
#endif

[Setup]
; identificador fijo: así las actualizaciones reemplazan la instalación anterior
AppId={{7B3F9C1E-5A42-4D8E-9E0B-A6A611E5D001}
AppName=AXAR Gallery Desktop
AppVersion={#Version}
AppVerName=AXAR Gallery Desktop {#Version}
AppPublisher=ARX Studio
DefaultDirName={localappdata}\Programs\AXAR Gallery Desktop
DefaultGroupName=AXAR Gallery Desktop
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=AXAR-Gallery-Desktop-Setup-{#Version}
SetupIconFile=..\recursos\icono\axar.ico
UninstallDisplayIcon={app}\axar-gallery-desktop.exe
UninstallDisplayName=AXAR Gallery Desktop
WizardStyle=modern
WizardImageFile=lateral.bmp
WizardSmallImageFile=pequena.bmp
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
VersionInfoVersion={#Version}.0
VersionInfoCompany=ARX Studio
VersionInfoDescription=Instalador de AXAR Gallery Desktop
VersionInfoProductName=AXAR Gallery Desktop
VersionInfoCopyright=ARX Studio. Todos los derechos reservados.

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "icono"; Description: "Crear un acceso directo en el escritorio"; GroupDescription: "Accesos directos:"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "axar-gallery-desktop.exe"; Flags: ignoreversion
Source: "..\recursos\fuentes\OFL-Jost.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion

[Icons]
Name: "{group}\AXAR Gallery Desktop"; Filename: "{app}\axar-gallery-desktop.exe"
Name: "{group}\Desinstalar AXAR Gallery Desktop"; Filename: "{uninstallexe}"
Name: "{autodesktop}\AXAR Gallery Desktop"; Filename: "{app}\axar-gallery-desktop.exe"; Tasks: icono

[Run]
Filename: "{app}\axar-gallery-desktop.exe"; Description: "Abrir AXAR Gallery Desktop"; Flags: nowait postinstall skipifsilent
; actualización automática (silenciosa): la app se vuelve a abrir sola
Filename: "{app}\axar-gallery-desktop.exe"; Flags: nowait; Check: WizardSilent

[Code]
// Al desinstalar: los datos de la app y el acceso guardado se CONSERVAN salvo que se pida lo
// contrario (en modo silencioso nunca se borra nada).
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Codigo: Integer;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    if not UninstallSilent then
      if MsgBox('¿Quieres borrar también tus datos de AXAR Gallery Desktop y el acceso a ImageKit guardado en este equipo?' + #13#10#13#10 +
                'Si vas a volver a instalarla, elige «No» y conservarás todo.',
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(ExpandConstant('{userappdata}\AXAR Gallery Desktop'), True, True, True);
        Exec('cmdkey.exe', '/delete:"AXAR Gallery Desktop/ImageKit"', '', SW_HIDE, ewWaitUntilTerminated, Codigo);
      end;
  end;
end;
