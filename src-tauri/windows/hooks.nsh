; Extra steps for the ConcoraKey installer (see bundle > windows > nsis > installerHooks).

!macro NSIS_HOOK_POSTUNINSTALL
  ; "Start with Windows" adds this value; remove it so Windows doesn't try to launch
  ; the deleted program at every sign-in. Skipped when uninstalling as part of an update.
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ConcoraKey"
  ${EndIf}
!macroend
