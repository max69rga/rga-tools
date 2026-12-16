; Installeur RGA Tools (version Rust).
; Compilation : makensis /DVERSION=4.0.0 /DEXE=..\target\release\rga-tools.exe /DOUT=..\dist\RGA-Tools-4.0.0-setup.exe installer\rga-tools.nsi
;
; - Installation par machine dans « Program Files\RGA Tools », comme la version Electron :
;   les postes déjà équipés passent à cette version par la mise à jour automatique.
; - Si une ancienne version Electron est présente, elle est désinstallée silencieusement d'abord.
; - Mode silencieux (/S) utilisé par la mise à jour ; « --force-run » relance l'application à la fin.

Unicode true
ManifestDPIAware true
RequestExecutionLevel admin
SetCompressor /SOLID lzma

!ifndef VERSION
  !error "Définir /DVERSION=x.y.z"
!endif
!ifndef EXE
  !define EXE "..\target\release\rga-tools.exe"
!endif
!ifndef OUT
  !define OUT "..\dist\RGA-Tools-${VERSION}-setup.exe"
!endif

!define APP "RGA Tools"
!define COMPANY "RGA Informatique"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\RGA.Tools"
!define UNINST_EXE "Uninstall ${APP}.exe"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

Name "${APP}"
OutFile "${OUT}"
InstallDir "$PROGRAMFILES64\${APP}"
InstallDirRegKey HKLM "${UNINST_KEY}" "InstallLocation"
BrandingText "${COMPANY}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "CompanyName" "${COMPANY}"
VIAddVersionKey "FileDescription" "Installation de ${APP}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "© ${COMPANY}"

!define MUI_ICON "..\build\icon.ico"
!define MUI_UNICON "..\build\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP}.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Lancer ${APP}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"

Var ForceRun
Var WantPawnIO

Function .onInit
  ${If} ${RunningX64}
    SetRegView 64
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "--force-run" $1
  ${IfNot} ${Errors}
    StrCpy $ForceRun "1"
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/PAWNIO" $1
  ${IfNot} ${Errors}
    StrCpy $WantPawnIO "1"
  ${EndIf}
FunctionEnd

; Attend que l'application se ferme (la mise à jour la ferme juste après avoir lancé l'installeur).
Function WaitAppClosed
  StrCpy $R1 0
  ${DoWhile} $R1 < 40
    ClearErrors
    ${IfNot} ${FileExists} "$INSTDIR\${APP}.exe"
      Return
    ${EndIf}
    FileOpen $R2 "$INSTDIR\${APP}.exe" a
    ${IfNot} ${Errors}
      FileClose $R2
      Return
    ${EndIf}
    Sleep 500
    IntOp $R1 $R1 + 1
  ${Loop}
  nsExec::Exec 'taskkill /f /im "${APP}.exe"'
  Sleep 1000
FunctionEnd

Section "${APP}" SecApp
  SectionIn RO
  SetShellVarContext all
  Call WaitAppClosed

  ; Ancienne version Electron : désinstallation silencieuse (fichiers, raccourcis, clés de registre).
  ${If} ${FileExists} "$INSTDIR\resources\app.asar"
    DetailPrint "Suppression de l'ancienne version (Electron)…"
    ${If} ${FileExists} "$INSTDIR\${UNINST_EXE}"
      ExecWait '"$INSTDIR\${UNINST_EXE}" /S /KEEP_APP_DATA _?=$INSTDIR'
    ${EndIf}
    RMDir /r "$INSTDIR\resources"
    RMDir /r "$INSTDIR\locales"
    Delete "$INSTDIR\*.dll"
    Delete "$INSTDIR\*.pak"
    Delete "$INSTDIR\*.bin"
    Delete "$INSTDIR\*.dat"
    Delete "$INSTDIR\*.json"
    Delete "$INSTDIR\LICENSE*"
    Delete "$INSTDIR\vk_swiftshader_icd.json"
  ${EndIf}

  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "/oname=${APP}.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\${UNINST_EXE}"

  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${APP}.exe"
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${APP}.exe"

  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${COMPANY}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP}.exe"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\${UNINST_EXE}"'
  WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINST_EXE}" /S'
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKLM "${UNINST_KEY}" "EstimatedSize" "$0"

SectionEnd

; Pilote PawnIO (température du processeur) : téléchargé depuis son GitHub officiel et contrôlé par l'application.
; Coché par défaut dans l'assistant. En mode silencieux (mise à jour automatique), aucun pilote n'est ajouté
; sans accord : il faut passer /PAWNIO. Un échec (pas d'Internet) n'empêche pas l'installation de RGA Tools.
Section "Pilote de capteurs PawnIO" SecPawnIO
  ${If} ${Silent}
  ${AndIf} $WantPawnIO != "1"
    Return
  ${EndIf}
  DetailPrint "Installation du pilote de capteurs PawnIO…"
  ClearErrors
  ExecWait '"$INSTDIR\${APP}.exe" --install-pawnio' $0
  ${If} ${Errors}
  ${OrIf} $0 != 0
    DetailPrint "PawnIO non installé : à relancer depuis RGA Tools, Paramètres."
    MessageBox MB_OK|MB_ICONINFORMATION "Le pilote de capteurs PawnIO n'a pas pu être installé (connexion Internet ?).$\r$\n$\r$\nRGA Tools fonctionne sans lui, mais n'affiche pas la température du processeur. Vous pourrez l'installer depuis Paramètres." /SD IDOK
  ${EndIf}
SectionEnd

; Relance après une mise à jour automatique.
Section "-Relance"
  ${If} $ForceRun == "1"
    Exec '"$INSTDIR\${APP}.exe"'
  ${EndIf}
SectionEnd

LangString DESC_App ${LANG_FRENCH} "L'application RGA Tools (obligatoire)."
LangString DESC_PawnIO ${LANG_FRENCH} "Nécessaire pour lire la température du processeur. Pilote signé et open source, téléchargé depuis son site officiel (connexion Internet requise)."
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} $(DESC_App)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecPawnIO} $(DESC_PawnIO)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function un.onInit
  ${If} ${RunningX64}
    SetRegView 64
  ${EndIf}
FunctionEnd

Section "Uninstall"
  SetShellVarContext all
  nsExec::Exec 'taskkill /f /im "${APP}.exe"'
  ; Règle de pare-feu ajoutée pour le partage des rapports sur smartphone.
  nsExec::Exec 'netsh advfirewall firewall delete rule name="RGA Tools - rapports sur smartphone"'
  Delete "$INSTDIR\${APP}.exe"
  Delete "$INSTDIR\${UNINST_EXE}"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  ; Fichiers extraits (capteurs LibreHardwareMonitor) ; les paramètres et rapports sont conservés.
  SetShellVarContext current
  RMDir /r "$LOCALAPPDATA\${APP}\lhm"
  RMDir "$LOCALAPPDATA\${APP}"
  DeleteRegKey HKLM "${UNINST_KEY}"
SectionEnd
