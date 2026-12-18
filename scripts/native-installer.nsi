Unicode true
!include "MUI2.nsh"
!ifndef VERSION
 !define VERSION "0.0.0"
!endif
Name "에브리백업 ${VERSION}"
OutFile "${__FILEDIR__}\..\release\EveryBackup-Rust-Setup-${VERSION}-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\EveryBackupRust"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "English"
Section "에브리백업 Rust"
 SetShellVarContext current
 SetOutPath "$INSTDIR"
 File /oname=EveryBackup.exe "${__FILEDIR__}\..\target\release\everybackup-native.exe"
 WriteUninstaller "$INSTDIR\Uninstall.exe"
 CreateShortcut "$DESKTOP\에브리백업 Rust.lnk" "$INSTDIR\EveryBackup.exe"
 CreateDirectory "$SMPROGRAMS\에브리백업 Rust"
 CreateShortcut "$SMPROGRAMS\에브리백업 Rust\에브리백업.lnk" "$INSTDIR\EveryBackup.exe"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\EveryBackupRust" "DisplayName" "에브리백업 Rust"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\EveryBackupRust" "UninstallString" '"$INSTDIR\Uninstall.exe"'
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\EveryBackupRust" "DisplayVersion" "${VERSION}"
SectionEnd
Section "Uninstall"
 SetShellVarContext current
 Delete "$DESKTOP\에브리백업 Rust.lnk"
 Delete "$SMPROGRAMS\에브리백업 Rust\에브리백업.lnk"
 RMDir "$SMPROGRAMS\에브리백업 Rust"
 DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "EveryBackupRust"
 DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\EveryBackupRust"
 Delete "$INSTDIR\EveryBackup.exe"
 Delete "$INSTDIR\Uninstall.exe"
 RMDir "$INSTDIR"
SectionEnd

