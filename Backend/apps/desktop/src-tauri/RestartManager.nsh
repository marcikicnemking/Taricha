; The Restart Manager calls that Tauri's installer uses. NSIS 3.08 doesn't
; have this file yet; newer versions bring their own.
!ifndef __WIN_RESTARTMANAGER_NSH
!define __WIN_RESTARTMANAGER_NSH
!include LogicLib.nsh

!define RmForceShutdown 1
!define RmRebootReasonPermissionDenied 1

; Leaves the session's handle in `out`, or nothing when it couldn't start.
!macro RestartManager_StartSession out
  Push $0
  Push $1
  System::Call 'RSTRTMGR::RmStartSession(*i .r1, i 0, w .n) i .r0'
  ${If} $0 = 0
    StrCpy ${out} $1
  ${Else}
    StrCpy ${out} ""
  ${EndIf}
  Pop $1
  Pop $0
!macroend

; $0 = 0 when it worked.
!macro RestartManager_RegisterFile session file
  System::Call 'RSTRTMGR::RmRegisterResources(i ${session}, i 1, *w "${file}", i 0, p 0, i 0, p 0) i .r0'
!macroend

!macro RestartManager_EndSession session
  System::Call 'RSTRTMGR::RmEndSession(i ${session})'
!macroend
!endif
