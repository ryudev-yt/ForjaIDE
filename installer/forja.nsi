Unicode true
; El NSIS oficial de Windows solo trae la variante x86, que también instala sin problema la app de 64 bits
!if /FileExists "${NSISDIR}/Stubs/lzma_solid-amd64-unicode"
  Target amd64-unicode
!endif
!include "MUI2.nsh"
!include "x64.nsh"
!define VERSION "0.1.0"
Name "Forja"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Forja"
InstallDirRegKey HKCU "Software\Forja" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "Forja ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Forja"
VIAddVersionKey "FileDescription" "Instalador de Forja"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Forja"
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\forja.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir Forja"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"
!define UN "Software\Microsoft\Windows\CurrentVersion\Uninstall\Forja"
!define WV "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Section
  SetOutPath "$INSTDIR"
  ClearErrors
  File "${BIN}\forja.exe"
  IfErrors 0 +3
    MessageBox MB_ICONEXCLAMATION "Cierra Forja y vuelve a ejecutar el instalador."
    Abort
  ; Solo hace falta al compilar con mingw; con MSVC va enlazada dentro del .exe
  File /nonfatal "${BIN}\WebView2Loader.dll"
  WriteUninstaller "$INSTDIR\desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\Forja.lnk" "$INSTDIR\forja.exe"
  CreateShortcut "$DESKTOP\Forja.lnk" "$INSTDIR\forja.exe"
  WriteRegStr HKCU "Software\Forja" "InstallDir" "$INSTDIR"
  ; "Abrir con Forja" en el menú contextual de los .uproject, sin cambiar el programa predeterminado
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.uproject\shell\Forja" "" "Abrir con Forja"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.uproject\shell\Forja" "Icon" "$INSTDIR\forja.exe"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.uproject\shell\Forja\command" "" '"$INSTDIR\forja.exe" "%1"'
  WriteRegStr HKCU "${UN}" "DisplayName" "Forja"
  WriteRegStr HKCU "${UN}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UN}" "DisplayIcon" "$INSTDIR\forja.exe"
  WriteRegStr HKCU "${UN}" "UninstallString" '"$INSTDIR\desinstalar.exe"'
  WriteRegDWORD HKCU "${UN}" "NoModify" 1
  WriteRegDWORD HKCU "${UN}" "NoRepair" 1
  ; WebView2 viene con Windows 11 y casi todos los Windows 10
  SetRegView 64
  ReadRegStr $0 HKLM "${WV}" "pv"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${EndIf}
  ${If} $0 == ""
    MessageBox MB_YESNO "Falta Microsoft WebView2, que Forja necesita para mostrar la ventana. ¿Abrir la página de descarga de Microsoft?" IDNO +2
    ExecShell "open" "https://developer.microsoft.com/microsoft-edge/webview2/"
  ${EndIf}
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\forja.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Forja.lnk"
  Delete "$DESKTOP\Forja.lnk"
  RMDir /r "$LOCALAPPDATA\Forja\index"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.uproject\shell\Forja"
  DeleteRegKey HKCU "Software\Forja"
  DeleteRegKey HKCU "${UN}"
SectionEnd
