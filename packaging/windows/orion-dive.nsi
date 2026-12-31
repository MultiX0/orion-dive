; The installer for Windows. It works for one user, asks for no administrator rights and for nothing else, and opens the program at the end.
; Called by pack.sh, which says VERSION, BUNDLE, FILES and OUT.

Unicode true
ManifestDPIAware true
ManifestSupportedOS Win10
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include LogicLib.nsh
!include WinVer.nsh
!include x64.nsh
!include FileFunc.nsh
!include nsDialogs.nsh
!include MUI2.nsh

!define PROGRAM "Orion Dive"
!ifdef NSIS_WIN32_MAKENSIS
  !define SLASH "\"
!else
  !define SLASH "/"
!endif
!define LISTED "Software\Microsoft\Windows\CurrentVersion\Uninstall\Orion Dive"
!define LINKS "Software\Classes\orion-dive"

Name "${PROGRAM}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Orion Dive"
BrandingText " "
ShowInstDetails nevershow
ShowUninstDetails nevershow
AutoCloseWindow true

VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${PROGRAM}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey FileDescription "${PROGRAM}"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey CompanyName "MultiX0"
VIAddVersionKey LegalCopyright "Copyright (c) 2026 MultiX0, MIT License"

!define MUI_ICON "..\..\app\windows\runner\resources\app_icon.ico"
!define MUI_UNICON "..\..\app\windows\runner\resources\app_icon.ico"
!insertmacro MUI_PAGE_INSTFILES
UninstPage custom un.Ask un.Asked
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English
!insertmacro MUI_LANGUAGE Arabic

LangString TooOld ${LANG_ENGLISH} "Orion Dive needs 64 bit Windows 10 (version 1903) or newer."
LangString TooOld ${LANG_ARABIC} "يحتاج Orion Dive إلى ويندوز 10 (الإصدار 1903) بنظام 64 بت أو أحدث."
LangString Leave ${LANG_ENGLISH} "Uninstall Orion Dive"
LangString Leave ${LANG_ARABIC} "إزالة Orion Dive"
LangString LeaveHow ${LANG_ENGLISH} "Your paired devices can no longer control this computer."
LangString LeaveHow ${LANG_ARABIC} "لن تتمكّن أجهزتك المقترنة من التحكّم بهذا الحاسوب بعد ذلك."
LangString Everything ${LANG_ENGLISH} "Also remove settings, paired devices, history and keys"
LangString Everything ${LANG_ARABIC} "إزالة الإعدادات والأجهزة المقترنة والسجل والمفاتيح أيضًا"
LangString Remove ${LANG_ENGLISH} "Uninstall"
LangString Remove ${LANG_ARABIC} "إزالة"

Var Box
Var All

; Asks the window and the program in the background to end, and waits until their files are free.
!macro EndBoth
  ${If} ${FileExists} "$INSTDIR\orion-dived.exe"
    nsExec::Exec '"$INSTDIR\orion-dived.exe" stop'
    Pop $0
  ${EndIf}
  FindWindow $0 "OrionDiveWindow"
  ${If} $0 <> 0
    System::Call 'user32::PostMessageW(p r0, i ${WM_CLOSE}, p 0, p 0)'
  ${EndIf}
  !insertmacro WaitFor "orion_dive.exe"
  !insertmacro WaitFor "orion-dived.exe"
!macroend

!macro WaitFor FILE
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    StrCpy $1 0
    ${Do}
      ClearErrors
      FileOpen $2 "$INSTDIR\${FILE}" a
      ${IfNot} ${Errors}
        FileClose $2
        ${ExitDo}
      ${EndIf}
      IntOp $1 $1 + 1
      ${If} $1 = 50
        nsExec::Exec 'taskkill /F /IM ${FILE}'
        Pop $0
      ${EndIf}
      Sleep 100
    ${LoopUntil} $1 = 80
  ${EndIf}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
  ${OrIfNot} ${AtLeastBuild} 18362
    MessageBox MB_ICONSTOP "$(TooOld)" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section
  !insertmacro EndBoth
  SetOutPath "$INSTDIR"
  File /r "${BUNDLE}${SLASH}*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortCut "$SMPROGRAMS\${PROGRAM}.lnk" "$INSTDIR\orion_dive.exe"

  WriteRegStr HKCU "${LINKS}" "" "URL:${PROGRAM}"
  WriteRegStr HKCU "${LINKS}" "URL Protocol" ""
  WriteRegStr HKCU "${LINKS}\DefaultIcon" "" "$INSTDIR\orion_dive.exe,0"
  WriteRegStr HKCU "${LINKS}\shell\open\command" "" '"$INSTDIR\orion_dive.exe" "%1"'
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

  WriteRegStr HKCU "${LISTED}" DisplayName "${PROGRAM}"
  WriteRegStr HKCU "${LISTED}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${LISTED}" DisplayIcon "$INSTDIR\orion_dive.exe"
  WriteRegStr HKCU "${LISTED}" Publisher "MultiX0"
  WriteRegStr HKCU "${LISTED}" URLInfoAbout "https://github.com/MultiX0/orion-dive"
  WriteRegStr HKCU "${LISTED}" InstallLocation "$INSTDIR"
  WriteRegStr HKCU "${LISTED}" UninstallString '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${LISTED}" QuietUninstallString '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${LISTED}" NoModify 1
  WriteRegDWORD HKCU "${LISTED}" NoRepair 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${LISTED}" EstimatedSize $0
SectionEnd

; The window starts the program in the background again if this computer was to be controlled. Without a window it is started here, and ends by
; itself when it is not needed.
Function .onInstSuccess
  ${If} ${Silent}
    Exec '"$INSTDIR\orion-dived.exe" serve'
  ${Else}
    Exec '"$INSTDIR\orion_dive.exe"'
  ${EndIf}
FunctionEnd

Function un.Ask
  !insertmacro MUI_HEADER_TEXT "$(Leave)" "$(LeaveHow)"
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateCheckbox} 0 8u 100% 12u "$(Everything)"
  Pop $Box
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$(Remove)"
  nsDialogs::Show
FunctionEnd

Function un.Asked
  ${NSD_GetState} $Box $All
FunctionEnd

Section Uninstall
  !insertmacro EndBoth
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PROGRAM}"
  DeleteRegKey HKCU "${LINKS}"
  DeleteRegKey HKCU "${LISTED}"
  Delete "$SMPROGRAMS\${PROGRAM}.lnk"
  !include "${FILES}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  ${If} $All = ${BST_CHECKED}
    RMDir /r "$APPDATA\Orion Dive"
    !macro Forget PROVIDER
      System::Call 'advapi32::CredDeleteW(w "Orion Dive/${PROVIDER}", i 1, i 0)'
    !macroend
    !insertmacro Forget claude
    !insertmacro Forget fish
    !insertmacro Forget elevenlabs
    !insertmacro Forget deepgram
    !insertmacro Forget openai
  ${EndIf}
SectionEnd
