; Runtime/user data is never owned by the desktop installer. Tauri normally
; offers /DELETEAPPDATA and a checkbox; always retain it for this launcher,
; including during upgrades and silent uninstall. Resources/exe only are removed.
!macro NSIS_HOOK_PREUNINSTALL
  StrCpy $DeleteAppDataCheckboxState 0
!macroend
