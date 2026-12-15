; Raven installer. Installs per user to %LOCALAPPDATA%\Raven, in place over 1.x (same folder,
; uninstall entry and Start menu shortcut the Tauri installer used).
; makensis /DVERSION=2.0.0 /DEXE=path\to\raven.exe /DOUT=path\to\Raven_2.0.0_x64-setup.exe installer.nsi
; Flags: /P passive (progress only, used by the updaters), /R start Raven when done, /S silent.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Raven"

Name "Raven"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Raven"
InstallDirRegKey HKCU "Software\ziavo\Raven" ""

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Raven"
VIAddVersionKey "FileDescription" "Raven installer"
VIAddVersionKey "CompanyName" "ziavo"
VIAddVersionKey "LegalCopyright" "ziavo"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh

!define MUI_ICON "icons\icon.ico"
!define MUI_UNICON "icons\icon.ico"

Var Passive
Var Restart

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!define MUI_FINISHPAGE_RUN "$INSTDIR\raven.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/P" $R1
  ${IfNot} ${Errors}
    StrCpy $Passive 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/R" $R1
  ${IfNot} ${Errors}
    StrCpy $Restart 1
  ${EndIf}
FunctionEnd

Function SkipIfPassive
  ${If} $Passive == 1
    Abort
  ${EndIf}
FunctionEnd

; The updater quits Raven right after starting this, so give it a moment, then force it.
Function CloseRaven
  StrCpy $R9 0
  ${DoWhile} ${FileExists} "$INSTDIR\raven.exe"
    ClearErrors
    FileOpen $R8 "$INSTDIR\raven.exe" a
    ${IfNot} ${Errors}
      FileClose $R8
      ${Break}
    ${EndIf}
    IntOp $R9 $R9 + 1
    ${If} $R9 = 6
      nsExec::Exec 'taskkill /F /IM raven.exe'
      Pop $R8
    ${ElseIf} $R9 > 20
      ${Break}
    ${EndIf}
    Sleep 500
  ${Loop}
FunctionEnd

Section
  ${If} $Passive == 1
    SetAutoClose true
  ${EndIf}
  Call CloseRaven
  SetOutPath "$INSTDIR"
  File "/oname=raven.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Raven.lnk" "$INSTDIR\raven.exe"

  WriteRegStr HKCU "Software\ziavo\Raven" "" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "Raven"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$\"$INSTDIR\raven.exe$\""
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "Publisher" "ziavo"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr HKCU "${UNINST}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" "$\"$INSTDIR\uninstall.exe$\" /S"
  WriteRegStr HKCU "${UNINST}" "MainBinaryName" "raven.exe"
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" $0

  ${If} $Restart == 1
    Exec '"$INSTDIR\raven.exe"'
  ${EndIf}
SectionEnd

Section Uninstall
  nsExec::Exec 'taskkill /F /IM raven.exe'
  Pop $0
  Sleep 500
  Delete "$INSTDIR\raven.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Raven.lnk"
  Delete "$DESKTOP\Raven.lnk"
  DeleteRegKey HKCU "${UNINST}"
  DeleteRegKey HKCU "Software\ziavo\Raven"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Raven"
  RMDir /r "$LOCALAPPDATA\com.ziavo.raven"
SectionEnd
