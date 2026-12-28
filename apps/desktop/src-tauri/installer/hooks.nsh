; Steps added to Tauri's NSIS installer (tauri.conf.json > bundle.windows.nsis.installerHooks).

; Disconnect the agent integrations while the executable still exists. Hooks left behind would
; make Claude Code and Antigravity call a deleted program.
;
; Skipped when Monarch is being replaced, so an update keeps the integrations on:
; - `/UPDATE` marks automatic updates;
; - a newer setup runs this uninstaller in place, from the install folder. A normal uninstall
;   runs from a temporary copy.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} $EXEDIR != $INSTDIR
    ClearErrors
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --monarch-remove-hooks' $0
    ${If} ${Errors}
    ${OrIf} $0 <> 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "Monarch could not disconnect from all of your AI tools. If Claude Code or Antigravity reports a missing Monarch hook, remove the Monarch entries from its settings." /SD IDOK
    ${EndIf}
  ${EndIf}
!macroend
