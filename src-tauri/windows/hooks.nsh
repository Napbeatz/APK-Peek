; APK Peek — installer hooks
; Registers the Explorer extension for the current user, so APK, XAPK, APKS and
; APKM files show the app's own icon (thumbnails and small icons) and a tooltip
; with its name and version.
;
; Notes:
;  - The installer is a 32-bit program. Without SetRegView 64 the COM entries
;    land in the 32-bit registry view, which 64-bit Explorer never reads.
;  - Each installer (x64 or ARM64) carries the DLL built for its own CPU,
;    because a DLL only loads into an Explorer of the same kind.
;  - Explorer keeps the DLL loaded: a loaded file cannot be overwritten, but it
;    can be renamed out of the way before the new one is copied.

!define APKPEEK_CLSID "{5B2F8C41-7D3E-4A96-B1C8-9E0F4A6D2C73}"
!define APKPEEK_THUMB "{e357fccd-a995-4576-b01f-234630154e96}"
!define APKPEEK_TIP "{00021500-0000-0000-C000-000000000046}"
!define APKPEEK_PROGID "APKPeek.Package"

!macro APKPEEK_EXT_ADD EXT
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.${EXT}\ShellEx\${APKPEEK_THUMB}" "" "${APKPEEK_CLSID}"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.${EXT}\ShellEx\${APKPEEK_TIP}" "" "${APKPEEK_CLSID}"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.${EXT}\shell\APKPeek" "MUIVerb" "APK Peek"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.${EXT}\shell\APKPeek" "Icon" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.${EXT}\shell\APKPeek\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
!macroend

!macro APKPEEK_EXT_REMOVE EXT
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.${EXT}\ShellEx\${APKPEEK_THUMB}"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.${EXT}\ShellEx\${APKPEEK_TIP}"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.${EXT}\shell\APKPeek"
  DeleteRegKey /ifempty HKCU "Software\Classes\SystemFileAssociations\.${EXT}\ShellEx"
  DeleteRegKey /ifempty HKCU "Software\Classes\SystemFileAssociations\.${EXT}\shell"
  DeleteRegKey /ifempty HKCU "Software\Classes\SystemFileAssociations\.${EXT}"
!macroend

!macro APKPEEK_CLEAN_REG
  DeleteRegKey HKCU "Software\Classes\CLSID\${APKPEEK_CLSID}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved" "${APKPEEK_CLSID}"
  DeleteRegKey HKCU "Software\Classes\${APKPEEK_PROGID}\ShellEx"
  !insertmacro APKPEEK_EXT_REMOVE "apk"
  !insertmacro APKPEEK_EXT_REMOVE "xapk"
  !insertmacro APKPEEK_EXT_REMOVE "apks"
  !insertmacro APKPEEK_EXT_REMOVE "apkm"
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; The publisher name changed after 1.0.0: remove the settings key kept under the old one.
  ReadRegStr $R8 HKCU "${UNINSTKEY}" "Publisher"
  StrCmp $R8 "" +4
  StrCmp $R8 "${MANUFACTURER}" +3
    DeleteRegKey HKCU "Software\$R8\${PRODUCTNAME}"
    DeleteRegKey /ifempty HKCU "Software\$R8"

  IfFileExists "$INSTDIR\apkpeek_shell.dll" 0 +3
    Delete /REBOOTOK "$INSTDIR\apkpeek_shell.old"
    Rename "$INSTDIR\apkpeek_shell.dll" "$INSTDIR\apkpeek_shell.old"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  SetRegView 32
  !insertmacro APKPEEK_CLEAN_REG
  SetRegView 64

  WriteRegStr HKCU "Software\Classes\CLSID\${APKPEEK_CLSID}" "" "APK Peek"
  WriteRegStr HKCU "Software\Classes\CLSID\${APKPEEK_CLSID}\InprocServer32" "" "$INSTDIR\apkpeek_shell.dll"
  WriteRegStr HKCU "Software\Classes\CLSID\${APKPEEK_CLSID}\InprocServer32" "ThreadingModel" "Apartment"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved" "${APKPEEK_CLSID}" "APK Peek"

  ; Thumbnails and tooltips work whichever program opens APK files.
  !insertmacro APKPEEK_EXT_ADD "apk"
  !insertmacro APKPEEK_EXT_ADD "xapk"
  !insertmacro APKPEEK_EXT_ADD "apks"
  !insertmacro APKPEEK_EXT_ADD "apkm"

  ; Small icons (List/Details) come from the file type APK Peek registers:
  ; "%1" tells Explorer to ask our icon handler for each file.
  WriteRegStr HKCU "Software\Classes\${APKPEEK_PROGID}\DefaultIcon" "" "%1"
  WriteRegStr HKCU "Software\Classes\${APKPEEK_PROGID}\ShellEx\IconHandler" "" "${APKPEEK_CLSID}"
  WriteRegStr HKCU "Software\Classes\${APKPEEK_PROGID}\ShellEx\${APKPEEK_THUMB}" "" "${APKPEEK_CLSID}"
  ; No small program badge over the thumbnail, no frame around it.
  WriteRegStr HKCU "Software\Classes\${APKPEEK_PROGID}" "TypeOverlay" ""
  WriteRegDWORD HKCU "Software\Classes\${APKPEEK_PROGID}" "Treatment" 0
  SetRegView lastused

  ; Ask Explorer to redraw icons and thumbnails.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  SetRegView 32
  !insertmacro APKPEEK_CLEAN_REG
  SetRegView 64
  !insertmacro APKPEEK_CLEAN_REG
  SetRegView lastused
  Delete /REBOOTOK "$INSTDIR\apkpeek_shell.dll"
  Delete /REBOOTOK "$INSTDIR\apkpeek_shell.old"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
