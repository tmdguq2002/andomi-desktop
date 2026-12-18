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

; UX-CHANGE-01 renamed the product from AndomiSpikeS1S2. NSIS sees the old
; installation as another app, so remove it here to avoid two copies and two
; sign-in launches. Never pass /DELETEAPPDATA: the schedule vault under
; $LOCALAPPDATA\${BUNDLEID} and the saved key must survive. Failures do not
; stop the installation.
!define ANDOMI_OLD_NAME "AndomiSpikeS1S2"
!define ANDOMI_OLD_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ANDOMI_OLD_NAME}"
Var AndomiOldUninstaller
Var AndomiOldDir
Var AndomiOldExit
Var AndomiFirst

!macro AndomiUnquote VAR
  StrCpy $AndomiFirst ${VAR} 1
  ${If} $AndomiFirst == '"'
    StrCpy ${VAR} ${VAR} "" 1
    StrCpy ${VAR} ${VAR} -1
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ClearErrors
  ReadRegStr $AndomiOldUninstaller HKCU "${ANDOMI_OLD_KEY}" "UninstallString"
  ReadRegStr $AndomiOldDir HKCU "${ANDOMI_OLD_KEY}" "InstallLocation"
  !insertmacro AndomiUnquote $AndomiOldUninstaller
  !insertmacro AndomiUnquote $AndomiOldDir
  StrCpy $AndomiOldExit ""
  ${If} $AndomiOldUninstaller != ""
  ${AndIf} $AndomiOldDir != ""
  ${AndIf} ${FileExists} "$AndomiOldUninstaller"
    ; _?= runs the old uninstaller in place, waits for it and leaves the
    ; uninstaller file and its folder behind.
    ClearErrors
    ExecWait '"$AndomiOldUninstaller" /S _?=$AndomiOldDir' $AndomiOldExit
    ${If} ${Errors}
      StrCpy $AndomiOldExit "failed"
    ${EndIf}
    ; Keep the uninstaller if it failed so the old app can still be removed.
    ${If} $AndomiOldExit == "0"
      Delete "$AndomiOldUninstaller"
      RMDir "$AndomiOldDir"
    ${EndIf}
  ${EndIf}
  ; Fallback for a failed or missing uninstaller. These names belong only to
  ; this product.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${ANDOMI_OLD_NAME}"
  Delete "$DESKTOP\${ANDOMI_OLD_NAME}.lnk"
  Delete "$SMPROGRAMS\${ANDOMI_OLD_NAME}.lnk"
  ${If} $AndomiOldUninstaller != ""
  ${AndIfNot} ${FileExists} "$AndomiOldUninstaller"
    DeleteRegKey HKCU "${ANDOMI_OLD_KEY}"
  ${EndIf}
  ClearErrors
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Same condition as Tauri's app data removal: the "delete app data" box or
  ; /DELETEAPPDATA, and not an update. A reinstall of the same version runs
  ; the old uninstaller without it, so the saved key survives. A missing
  ; credential is not an error.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    System::Call 'advapi32::CredDeleteW(w "${BUNDLEID}/exaone-api-key", i 1, i 0) i .r0'
  ${EndIf}
!macroend
