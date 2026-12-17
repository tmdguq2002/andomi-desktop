; Tauri CLI 2.13.1 declares its flags after including this file. Expand our
; GUI init function at the finish-page hook, where those flags are in scope.
!define MUI_CUSTOMFUNCTION_GUIINIT AndomiGuiInit
Var AndomiDoubleClick

!macro NSIS_HOOK_PREFINISHPAGE
  Function AndomiGuiInit
    ; Use Tauri's visible progress-only flow when launched without switches.
    ; /S, /P, /R and updater invocations retain their normal semantics.
    ${If} $InstallerArgs == ""
      StrCpy $PassiveMode 1
      StrCpy $AndomiDoubleClick 1
    ${EndIf}
  FunctionEnd
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Tauri creates the desktop shortcut in passive and silent mode. Its
  ; uninstaller removes that shortcut and the HKCU Run value named PRODUCTNAME.
  ClearErrors
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}" '$\"$INSTDIR\${MAINBINARYNAME}.exe$\"'
  ${If} ${Errors}
    MessageBox MB_ICONSTOP "Could not register Andomi for sign-in." /SD IDOK
    Abort
  ${EndIf}
  ${If} $AndomiDoubleClick = 1
    Call RunMainBinary
  ${EndIf}
!macroend
