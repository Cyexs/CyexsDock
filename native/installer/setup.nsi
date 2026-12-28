; The setup of CyexsDock. Built by scripts\release.ps1:
;   makensis /DVERSION=2.0.0 /DEXE=<cyexs.exe> /DOUT=<setup.exe> setup.nsi
;
; For this user without an administrator, or over an installation that is
; there for everybody (as CyexsDock 1.x often is), with one.
; Its own updater and 1.x's start it as: /S /R [/ALLUSERS | /CURRENTUSER] [/D=folder]
;   /S  no windows    /R  start CyexsDock afterwards    /P  as /S (from Tauri's updater)

Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh

!define NAME "CyexsDock"
!define PROGRAM "cyexs.exe"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
; 1.x listed itself here as well.
!define OLDKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Cyexs"

Name "${NAME}"
OutFile "${OUT}"
BrandingText "${NAME} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${NAME}"
VIAddVersionKey FileDescription "${NAME} Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "GPL-3.0"

!define MUI_ICON "..\res\cyexsdock.ico"
!define MUI_UNICON "..\res\cyexsdock.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION StartIt

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Turkish"

LangString InUse ${LANG_ENGLISH} "CyexsDock is still running and couldn't be replaced. Close it and try again."
LangString InUse ${LANG_TURKISH} "CyexsDock hâlâ çalışıyor ve değiştirilemedi. Kapatıp yeniden deneyin."
LangString DataToo ${LANG_ENGLISH} "Also delete your settings, notes and clipboard history?"
LangString DataToo ${LANG_TURKISH} "Ayarlarınız, notlarınız ve pano geçmişiniz de silinsin mi?"

Var Everybody
Var Restart

; Sets $Everybody aside from the shell's folders and the registry's half.
!macro SCOPE
  ${If} $Everybody == 1
    SetShellVarContext all
  ${Else}
    SetShellVarContext current
  ${EndIf}
!macroend

; Goes on as an administrator, when this isn't one yet.
!macro ELEVATE ARGS
  UserInfo::GetAccountType
  Pop $1
  ${If} $1 != "Admin"
    ClearErrors
    ExecShell "runas" "$EXEPATH" `${ARGS}`
    ${If} ${Errors}
      ; Refused: what was running is started again.
      ${If} $Restart == 1
        Call StartIt
      ${EndIf}
      SetErrorLevel 5
    ${EndIf}
    Quit
  ${EndIf}
!macroend

Function .onInit
  SetRegView 64
  ${GetParameters} $R0
  StrCpy $Everybody 0
  StrCpy $Restart 0
  ClearErrors
  ${GetOptions} $R0 "/R" $R1
  ${IfNot} ${Errors}
    StrCpy $Restart 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/P" $R1
  ${IfNot} ${Errors}
    SetSilent silent
  ${EndIf}

  ; Where it is already, for whom.
  ReadRegStr $2 HKLM "${KEY}" "InstallLocation"
  ReadRegStr $3 HKCU "${KEY}" "InstallLocation"
  ClearErrors
  ${GetOptions} $R0 "/ALLUSERS" $R1
  ${IfNot} ${Errors}
    StrCpy $Everybody 1
  ${Else}
    ClearErrors
    ${GetOptions} $R0 "/CURRENTUSER" $R1
    ${If} ${Errors}
    ${AndIf} $2 != ""
    ${AndIf} $3 == ""
      StrCpy $Everybody 1
    ${EndIf}
  ${EndIf}

  ${If} $Everybody == 1
    StrCpy $4 $2
  ${Else}
    StrCpy $4 $3
  ${EndIf}
  ; 1.x writes the folder in quotes.
  StrCpy $5 $4 1
  ${If} $5 == '"'
    StrCpy $4 $4 -1 1
  ${EndIf}
  ${If} $INSTDIR == ""
    ${If} $4 != ""
      StrCpy $INSTDIR $4
    ${ElseIf} $Everybody == 1
      StrCpy $INSTDIR "$PROGRAMFILES64\${NAME}"
    ${Else}
      StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${NAME}"
    ${EndIf}
  ${EndIf}

  ${If} $Everybody == 1
    ; /D has to come last, and is no part of $R0.
    StrCpy $6 "/ALLUSERS"
    ${If} ${Silent}
      StrCpy $6 "$6 /S"
    ${EndIf}
    ${If} $Restart == 1
      StrCpy $6 "$6 /R"
    ${EndIf}
    !insertmacro ELEVATE '$6 /D=$INSTDIR'
  ${EndIf}
  !insertmacro SCOPE
FunctionEnd

; Through Explorer, so that it never runs as an administrator.
Function StartIt
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${PROGRAM}"'
FunctionEnd

Function .onInstSuccess
  ${If} ${Silent}
  ${AndIf} $Restart == 1
    Call StartIt
  ${EndIf}
FunctionEnd

Section
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "/oname=${PROGRAM}" "${EXE}"
  ; The new program knows how to end the old one so that Windows gets its
  ; taskbar back. 1.x ends when its window is closed.
  nsExec::Exec '"$PLUGINSDIR\${PROGRAM}" --quit'
  Pop $0
  ${For} $1 1 20
    ClearErrors
    ${If} ${FileExists} "$INSTDIR\${PROGRAM}"
      Delete "$INSTDIR\${PROGRAM}"
    ${EndIf}
    ${IfNot} ${FileExists} "$INSTDIR\${PROGRAM}"
      ${ExitFor}
    ${EndIf}
    ${If} $1 == 1
      nsExec::Exec 'taskkill /IM ${PROGRAM}'
      Pop $0
    ${ElseIf} $1 == 12
      nsExec::Exec 'taskkill /F /IM ${PROGRAM}'
      Pop $0
    ${EndIf}
    Sleep 500
  ${Next}
  ${If} ${FileExists} "$INSTDIR\${PROGRAM}"
    MessageBox MB_OK|MB_ICONSTOP "$(InUse)" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}

  SetOutPath "$INSTDIR"
  File "/oname=${PROGRAM}" "${EXE}"
  File "/oname=LICENSE.txt" "..\..\LICENSE"
  File "/oname=LICENSE-PixelPerch.txt" "..\LICENSE-PixelPerch"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; The updater reads for whom it is installed.
  FileOpen $0 "$INSTDIR\.install-scope" w
  ${If} $Everybody == 1
    FileWrite $0 "all-users"
  ${Else}
    FileWrite $0 "user"
  ${EndIf}
  FileClose $0

  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${PROGRAM}"
  ${IfNot} ${Silent}
    CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${PROGRAM}"
  ${EndIf}

  WriteRegStr SHCTX "${KEY}" "DisplayName" "${NAME}"
  WriteRegStr SHCTX "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${KEY}" "DisplayIcon" "$INSTDIR\${PROGRAM}"
  WriteRegStr SHCTX "${KEY}" "Publisher" "Cyexs"
  WriteRegStr SHCTX "${KEY}" "URLInfoAbout" "https://github.com/Cyexs/CyexsDock"
  WriteRegStr SHCTX "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr SHCTX "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr SHCTX "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD SHCTX "${KEY}" "NoModify" 1
  WriteRegDWORD SHCTX "${KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD SHCTX "${KEY}" "EstimatedSize" $0
  ReadRegStr $0 SHCTX "${OLDKEY}" "InstallLocation"
  ${If} $0 == $INSTDIR
    DeleteRegKey SHCTX "${OLDKEY}"
  ${EndIf}
SectionEnd

Function un.onInit
  SetRegView 64
  StrCpy $Everybody 0
  ReadRegStr $2 HKLM "${KEY}" "InstallLocation"
  ${If} $2 == $INSTDIR
    StrCpy $Everybody 1
    UserInfo::GetAccountType
    Pop $1
    ${If} $1 != "Admin"
      ${GetParameters} $R0
      ExecShell "runas" "$INSTDIR\uninstall.exe" "$R0"
      Quit
    ${EndIf}
  ${EndIf}
  !insertmacro SCOPE
FunctionEnd

Section Uninstall
  nsExec::Exec '"$INSTDIR\${PROGRAM}" --quit'
  Pop $0
  ${For} $1 1 10
    Delete "$INSTDIR\${PROGRAM}"
    ${IfNot} ${FileExists} "$INSTDIR\${PROGRAM}"
      ${ExitFor}
    ${EndIf}
    Sleep 500
  ${Next}
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\LICENSE-PixelPerch.txt"
  Delete "$INSTDIR\.install-scope"
  Delete "$INSTDIR\uninstall.exe"
  ; Only when nothing of anybody else's is in it.
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  DeleteRegKey SHCTX "${KEY}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${NAME}"
  ; The task at sign-in (src/autostart/task.rs).
  nsExec::Exec 'schtasks /delete /tn "${NAME}" /f'
  Pop $0
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(DataToo)" /SD IDNO IDNO keep
    SetShellVarContext current
    RMDir /r "$APPDATA\com.yerel.kovan\native"
  keep:
SectionEnd
