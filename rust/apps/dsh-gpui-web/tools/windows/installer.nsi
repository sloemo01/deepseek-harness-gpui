Unicode true
RequestExecutionLevel user
!include "MUI2.nsh"
!include "x64.nsh"
!define PRODUCT "DeepSeek Harness GPUI"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\DSH-GPUI"
!define WEBVIEW "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Name "${PRODUCT}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\${PRODUCT}"
SetCompressor /SOLID zlib
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  SetShellVarContext current
  ${IfNot} ${RunningX64}
    Abort
  ${EndIf}
  SetRegView 32
  ReadRegStr $0 HKLM "${WEBVIEW}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "${WEBVIEW}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_ICONSTOP|MB_OK "Install the Microsoft Edge WebView2 Evergreen Runtime from https://developer.microsoft.com/microsoft-edge/webview2/ and run setup again." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
  SetRegView 64
  !ifdef TEST_ROOT
    StrCpy $INSTDIR "${TEST_ROOT}\app"
  !else
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${PRODUCT}"
  !endif
  IfFileExists "$INSTDIR\*.*" 0 fresh
  MessageBox MB_OK|MB_ICONSTOP "This folder already exists. Uninstall the previous version first. You can keep your chats." /SD IDOK
  SetErrorLevel 3
  Abort
  fresh:
FunctionEnd

Section "Install"
  SetOutPath "$INSTDIR"
  SetOverwrite off
  ClearErrors
  File /r "${PAYLOAD}\*"
  SetOutPath "$INSTDIR\node_modules"
  File /r /x ".vite" /x ".vite-temp" /x ".package-lock.json" "${MODULES}\*"
  SetOutPath "$INSTDIR\web-dist"
  File /r "${WEB_DIST}\*"
  SetOutPath "$INSTDIR"
  IfErrors failed
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  IfErrors failed
  !ifndef TEST_ROOT
    CreateShortcut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\dsh-native.exe" "" "$INSTDIR\tray-windows.ico"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${PRODUCT}"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\tray-windows.ico"
    WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
    IfErrors failed
  !endif
  Goto done
  failed:
    MessageBox MB_ICONSTOP|MB_OK "Setup could not finish. Check available disk space and access to the installation folder." /SD IDOK
    SetErrorLevel 4
    Abort
  done:
SectionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
  !ifdef TEST_ROOT
    StrCpy $0 "${TEST_ROOT}\app"
    StrCpy $1 "${TEST_ROOT}\data"
  !else
    StrCpy $0 "$LOCALAPPDATA\Programs\${PRODUCT}"
    StrCpy $1 "$APPDATA\${PRODUCT}"
  !endif
  StrCmp $INSTDIR $0 valid
  SetErrorLevel 5
  Abort
  valid:
FunctionEnd

Section "Uninstall"
  SetOutPath "$TEMP"
  ClearErrors
  IfFileExists "$INSTDIR\dsh-native.exe" 0 host
  Rename "$INSTDIR\dsh-native.exe" "$INSTDIR\dsh-native.removing"
  IfErrors locked
  host:
  IfFileExists "$INSTDIR\dsh.exe" 0 remove
  Rename "$INSTDIR\dsh.exe" "$INSTDIR\dsh.removing"
  IfErrors restore
  remove:
  !include "${REMOVE_FILES}"
  IfErrors locked
  Delete "$INSTDIR\dsh-native.removing"
  Delete "$INSTDIR\dsh.removing"
  IfErrors locked
  !ifndef TEST_ROOT
    Delete "$SMPROGRAMS\${PRODUCT}.lnk"
    DeleteRegKey HKCU "${UNINSTALL}"
  !endif
  IfFileExists "$1\*.*" 0 keep
  MessageBox MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION "Also permanently delete your GPUI chats, settings and saved credentials? Choose No to keep them." /SD IDNO IDNO keep
  RMDir /r "$1"
  IfErrors locked
  keep:
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Goto done
  restore:
    Rename "$INSTDIR\dsh-native.removing" "$INSTDIR\dsh-native.exe"
  locked:
    MessageBox MB_OK|MB_ICONSTOP "Close DeepSeek Harness GPUI using Quit and try again. Some files could not be removed." /SD IDOK
    SetErrorLevel 6
    Abort
  done:
SectionEnd
