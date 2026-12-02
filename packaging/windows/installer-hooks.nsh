; Hooks for the Tauri NSIS installer (crates/hlab-desktop/tauri.release.conf.json).
; The installer puts hlab-desktop.exe and the hlab CLI in $INSTDIR; these put $INSTDIR on
; the user's PATH so agents can call `hlab`, and take it off again on uninstall. Updates
; run the installer again, so adding checks first that the folder is not there already.

Var HlabHaystack
Var HlabNeedle
Var HlabFound
Var HlabPart
Var HlabLength
Var HlabPath

; Sets $HlabFound to where $HlabNeedle starts in $HlabHaystack, or -1. StrCmp ignores
; case, as Windows paths do.
!macro HLAB_FIND_FUNCTION PREFIX
Function ${PREFIX}HlabFind
  StrLen $HlabLength $HlabNeedle
  StrCpy $HlabFound 0
  hlab_find_next:
    StrCpy $HlabPart $HlabHaystack $HlabLength $HlabFound
    StrCmp $HlabPart "" hlab_find_none
    StrCmp $HlabPart $HlabNeedle hlab_find_done
    IntOp $HlabFound $HlabFound + 1
    Goto hlab_find_next
  hlab_find_none:
    StrCpy $HlabFound -1
  hlab_find_done:
FunctionEnd
!macroend
!insertmacro HLAB_FIND_FUNCTION ""
!insertmacro HLAB_FIND_FUNCTION "un."

!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $HlabPath HKCU "Environment" "Path"
  StrCpy $HlabHaystack ";$HlabPath;"
  StrCpy $HlabNeedle ";$INSTDIR;"
  Call HlabFind
  ${If} $HlabFound == -1
    ${If} $HlabPath == ""
      WriteRegExpandStr HKCU "Environment" "Path" "$INSTDIR"
    ${Else}
      WriteRegExpandStr HKCU "Environment" "Path" "$HlabPath;$INSTDIR"
    ${EndIf}
    ; HWND_BROADCAST, WM_SETTINGCHANGE: new terminals see the new PATH.
    SendMessage 0xFFFF 0x001A 0 "STR:Environment" /TIMEOUT=500
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ReadRegStr $HlabPath HKCU "Environment" "Path"
  StrCpy $HlabHaystack ";$HlabPath;"
  StrCpy $HlabNeedle ";$INSTDIR;"
  Call un.HlabFind
  ${If} $HlabFound != -1
    ; Keep what comes before and after ";$INSTDIR;", joined by one ";", then drop the
    ; ";" added at both ends.
    StrCpy $HlabPart $HlabHaystack $HlabFound
    IntOp $HlabFound $HlabFound + $HlabLength
    StrCpy $HlabPath $HlabHaystack "" $HlabFound
    StrCpy $HlabPath "$HlabPart;$HlabPath"
    StrCpy $HlabPath $HlabPath "" 1
    StrCpy $HlabPath $HlabPath -1
    WriteRegExpandStr HKCU "Environment" "Path" "$HlabPath"
    SendMessage 0xFFFF 0x001A 0 "STR:Environment" /TIMEOUT=500
  ${EndIf}
!macroend
