; Hooks for the Tauri NSIS installer (crates/rlab-desktop/tauri.release.conf.json).
; The installer puts rlab-desktop.exe and the rlab CLI in $INSTDIR; these put $INSTDIR on
; the user's PATH so agents can call `rlab`, and take it off again on uninstall. Updates
; run the installer again, so adding checks first that the folder is not there already.

Var RlabHaystack
Var RlabNeedle
Var RlabFound
Var RlabPart
Var RlabLength
Var RlabPath

; Sets $RlabFound to where $RlabNeedle starts in $RlabHaystack, or -1. StrCmp ignores
; case, as Windows paths do.
!macro RLAB_FIND_FUNCTION PREFIX
Function ${PREFIX}RlabFind
  StrLen $RlabLength $RlabNeedle
  StrCpy $RlabFound 0
  rlab_find_next:
    StrCpy $RlabPart $RlabHaystack $RlabLength $RlabFound
    StrCmp $RlabPart "" rlab_find_none
    StrCmp $RlabPart $RlabNeedle rlab_find_done
    IntOp $RlabFound $RlabFound + 1
    Goto rlab_find_next
  rlab_find_none:
    StrCpy $RlabFound -1
  rlab_find_done:
FunctionEnd
!macroend
!insertmacro RLAB_FIND_FUNCTION ""
!insertmacro RLAB_FIND_FUNCTION "un."

!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $RlabPath HKCU "Environment" "Path"
  StrCpy $RlabHaystack ";$RlabPath;"
  StrCpy $RlabNeedle ";$INSTDIR;"
  Call RlabFind
  ${If} $RlabFound == -1
    ${If} $RlabPath == ""
      WriteRegExpandStr HKCU "Environment" "Path" "$INSTDIR"
    ${Else}
      WriteRegExpandStr HKCU "Environment" "Path" "$RlabPath;$INSTDIR"
    ${EndIf}
    ; HWND_BROADCAST, WM_SETTINGCHANGE: new terminals see the new PATH.
    SendMessage 0xFFFF 0x001A 0 "STR:Environment" /TIMEOUT=500
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ReadRegStr $RlabPath HKCU "Environment" "Path"
  StrCpy $RlabHaystack ";$RlabPath;"
  StrCpy $RlabNeedle ";$INSTDIR;"
  Call un.RlabFind
  ${If} $RlabFound != -1
    ; Keep what comes before and after ";$INSTDIR;", joined by one ";", then drop the
    ; ";" added at both ends.
    StrCpy $RlabPart $RlabHaystack $RlabFound
    IntOp $RlabFound $RlabFound + $RlabLength
    StrCpy $RlabPath $RlabHaystack "" $RlabFound
    StrCpy $RlabPath "$RlabPart;$RlabPath"
    StrCpy $RlabPath $RlabPath "" 1
    StrCpy $RlabPath $RlabPath -1
    WriteRegExpandStr HKCU "Environment" "Path" "$RlabPath"
    SendMessage 0xFFFF 0x001A 0 "STR:Environment" /TIMEOUT=500
  ${EndIf}
!macroend
