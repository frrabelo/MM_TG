; NSIS Installer Script — MauMauGram (Xerife TeleDisco + CloneChat)
!include "MUI2.nsh"

Name "MauMauGram (Xerife TeleDisco)"
OutFile "..\..\dist\MauMauGram-Setup-x64.exe"
InstallDir "$PROGRAMFILES64\MauMauGram"
RequestExecutionLevel admin

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\..\LICENSES\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_LANGUAGE "PortugueseBR"

Section "MainSection" SEC01
  SetOutPath "$INSTDIR"
  File "..\..\target\release\xerife-desktop.exe"
  File "..\..\mtproto-daemon\bin\teledisco-mtproto.exe"
  File "..\..\mtproto-daemon\bin\teledisco-cli.exe"
  File "..\..\LICENSES\LICENSE"
  File "..\..\LICENSES\LICENSE-winfsp.txt"
  File "..\..\LICENSES\THIRD-PARTY-NOTICES.md"

  SetOutPath "$INSTDIR\vendor"
  File /nonfatal "..\..\vendor\windows\rclone.exe"
  File /nonfatal "..\..\vendor\windows\winfsp.msi"
  File /nonfatal "..\..\vendor\windows\ffmpeg.exe"
  File /nonfatal "..\..\vendor\windows\ffprobe.exe"

  CreateShortCut "$DESKTOP\MauMauGram.lnk" "$INSTDIR\xerife-desktop.exe"
  CreateDirectory "$SMPROGRAMS\MauMauGram"
  CreateShortCut "$SMPROGRAMS\MauMauGram\MauMauGram.lnk" "$INSTDIR\xerife-desktop.exe"
  CreateShortCut "$SMPROGRAMS\MauMauGram\Desinstalar.lnk" "$INSTDIR\Uninstall.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\MauMauGram.lnk"
  RMDir /r "$SMPROGRAMS\MauMauGram"
  RMDir /r "$INSTDIR"
SectionEnd
