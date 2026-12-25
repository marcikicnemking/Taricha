; The look of the setup: one dark window where the newt fills with color while
; Taricha installs. Tauri includes this file (installerHooks in tauri.conf.json)
; before it lists its pages, so the pages here take the place of its own ones.
; The uninstaller keeps the usual windows. Pictures: this folder, five sizes of
; dark (empty), color (full) and button.

!define MUI_CUSTOMFUNCTION_GUIINIT TarichaWindow
AutoCloseWindow true
ShowInstDetails nevershow

!define TARICHA_BACK 120B08
!define TARICHA_TEXT F0E2D2
!define TARICHA_QUIET A8968A
!define TARICHA_ORANGE F0742A

Var TarichaDpi
Var TarichaDlg
Var TarichaColor     ; the full newt, shown from the bottom up to the level
Var TarichaNumber
Var TarichaPath
Var TarichaDesktop
Var TarichaLevel
Var TarichaTo
Var TarichaDone      ; the pages of Tauri between ours are passed over
Var TarichaBig
Var TarichaNormal
Var TarichaSmall
Var TarichaLink
Var TarichaStrong

; A measure for 96 dots an inch, for this screen.
!macro TarichaPx out value
  IntOp ${out} ${value} * $TarichaDpi
  IntOp ${out} ${out} / 96
!macroend

; Text or link at a place, in a font and a color. Leaves its handle in $0.
!macro TarichaPut kind x y w h text font color back
  !insertmacro TarichaPx $1 ${x}
  !insertmacro TarichaPx $2 ${y}
  !insertmacro TarichaPx $3 ${w}
  !insertmacro TarichaPx $4 ${h}
  ${NSD_Create${kind}} $1 $2 $3 $4 "${text}"
  Pop $0
  SendMessage $0 ${WM_SETFONT} ${font} 1
  SetCtlColors $0 ${color} ${back}
!macroend

!macro TarichaPicture name w h out
  !insertmacro TarichaPx $1 ${w}
  !insertmacro TarichaPx $2 ${h}
  System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\${name}.bmp", i 0, i r1, i r2, i 0x10) p.r0'
  StrCpy ${out} $0
!macroend

!macro TarichaFiles size
  File "/oname=$PLUGINSDIR\dark.bmp" "${TAURIDIR}/installer/dark-${size}.bmp"
  File "/oname=$PLUGINSDIR\color.bmp" "${TAURIDIR}/installer/color-${size}.bmp"
  File "/oname=$PLUGINSDIR\button.bmp" "${TAURIDIR}/installer/button-${size}.bmp"
!macroend

; What the first and the last page have in common: `picture` is dark or color.
!macro TarichaPage picture title text
  nsDialogs::Create 1018
  Pop $TarichaDlg
  SetCtlColors $TarichaDlg ${TARICHA_TEXT} ${TARICHA_BACK}
  !insertmacro TarichaPut Label 36 38 260 48 "${title}" $TarichaBig ${TARICHA_TEXT} ${TARICHA_BACK}
  !insertmacro TarichaPut Label 36 94 250 80 "${text}" $TarichaNormal ${TARICHA_TEXT} ${TARICHA_BACK}
  !insertmacro TarichaPut Bitmap 284 28 344 344 "" 0 ${TARICHA_TEXT} ${TARICHA_BACK}
  StrCpy $5 $0
  !insertmacro TarichaPicture ${picture} 344 344 $6
  SendMessage $5 ${STM_SETIMAGE} 0 $6
!macroend

; The orange button: a picture with a link on it, which has the keyboard. A link
; writes from its left side, so it gets the width of its text and lies centered.
!macro TarichaButton text
  System::Call 'user32::GetDC(p $TarichaDlg) p.r1'
  System::Call 'gdi32::SelectObject(p r1, p $TarichaStrong)'
  StrLen $2 "${text}"
  System::Call '*(i, i) p.r3'
  System::Call 'gdi32::GetTextExtentPoint32W(p r1, w "${text}", i r2, p r3)'
  System::Call '*$3(i.r8, i.r9)'
  System::Free $3
  System::Call 'user32::ReleaseDC(p $TarichaDlg, p r1)'
  IntOp $8 $8 + 6
  !insertmacro TarichaPx $1 98        ; the middle of the button
  IntOp $2 $8 / 2
  IntOp $1 $1 - $2
  !insertmacro TarichaPx $2 339
  !insertmacro TarichaPx $4 20
  ${NSD_CreateLink} $1 $2 $8 $4 "${text}"
  Pop $7
  SendMessage $7 ${WM_SETFONT} $TarichaStrong 1
  SetCtlColors $7 1A0D06 ${TARICHA_ORANGE}
  ${NSD_OnClick} $7 TarichaNext
  !insertmacro TarichaPut Bitmap 36 330 124 38 "" 0 ${TARICHA_TEXT} ${TARICHA_BACK}
  StrCpy $5 $0
  !insertmacro TarichaPicture button 124 38 $6
  SendMessage $5 ${STM_SETIMAGE} 0 $6
  ${NSD_OnClick} $5 TarichaNext
!macroend

!macro TarichaStatic style x y w h text out
  !insertmacro TarichaPx $1 ${x}
  !insertmacro TarichaPx $2 ${y}
  !insertmacro TarichaPx $3 ${w}
  !insertmacro TarichaPx $4 ${h}
  System::Call 'user32::CreateWindowExW(i 0, w "STATIC", p 0, i ${style}, i r1, i r2, i r3, i r4, p $TarichaDlg, p 0, p 0, p 0) p.r0'
  StrCpy ${out} $0
  ; Not in the call above: an apostrophe in a text there makes the setup crash.
  SendMessage $0 ${WM_SETTEXT} 0 "STR:${text}"
  SetCtlColors $0 ${TARICHA_TEXT} ${TARICHA_BACK}
!macroend

!macroundef MUI_PAGE_WELCOME
!macro MUI_PAGE_WELCOME
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE

  Function TarichaWindow
    System::Call 'user32::GetDpiForWindow(p $HWNDPARENT) i.r0'
    ${If} $0 = 0
    ${OrIf} $0 == error
      StrCpy $0 96
    ${EndIf}
    StrCpy $TarichaDpi $0

    InitPluginsDir
    ${If} $TarichaDpi <= 96
      !insertmacro TarichaFiles 100
    ${ElseIf} $TarichaDpi <= 120
      !insertmacro TarichaFiles 125
    ${ElseIf} $TarichaDpi <= 144
      !insertmacro TarichaFiles 150
    ${ElseIf} $TarichaDpi <= 168
      !insertmacro TarichaFiles 175
    ${Else}
      !insertmacro TarichaFiles 200
    ${EndIf}

    CreateFont $TarichaBig "Segoe UI" 24 700
    CreateFont $TarichaNormal "Segoe UI" 11 400
    CreateFont $TarichaSmall "Segoe UI" 9 400
    CreateFont $TarichaLink "Segoe UI" 11 400 /UNDERLINE
    CreateFont $TarichaStrong "Segoe UI" 11 700

    ; Tauri's own controls go out of sight, but stay: Enter presses Next.
    StrCpy $1 0
    ${Do}
      System::Call 'user32::FindWindowExW(p $HWNDPARENT, p r1, p 0, p 0) p.r1'
      ${If} $1 P= 0
        ${ExitDo}
      ${EndIf}
      System::Call 'user32::SetWindowPos(p r1, p 0, i -9000, i 0, i 0, i 0, i 0x15)'
      System::Call 'user32::GetWindowLongW(p r1, i -16) i.r2'
      IntOp $2 $2 & 0xFFFEFFFF
      System::Call 'user32::SetWindowLongW(p r1, i -16, i r2)'
    ${Loop}

    ; The window, in the middle of the screen
    !insertmacro TarichaPx $1 640
    !insertmacro TarichaPx $2 400
    GetDlgItem $0 $HWNDPARENT 1018
    System::Call 'user32::SetWindowPos(p r0, p 0, i 0, i 0, i r1, i r2, i 0x14)'
    System::Call '*(i, i, i, i) p.r9'
    System::Call 'user32::GetWindowRect(p $HWNDPARENT, p r9)'
    System::Call '*$9(i.r3, i.r4, i.r5, i.r6)'
    System::Call 'user32::GetClientRect(p $HWNDPARENT, p r9)'
    System::Call '*$9(i, i, i.r7, i.r8)'
    System::Free $9
    IntOp $1 $1 + $5
    IntOp $1 $1 - $3
    IntOp $1 $1 - $7
    IntOp $2 $2 + $6
    IntOp $2 $2 - $4
    IntOp $2 $2 - $8
    System::Call 'user32::GetSystemMetrics(i 0) i.r3'
    System::Call 'user32::GetSystemMetrics(i 1) i.r4'
    IntOp $3 $3 - $1
    IntOp $3 $3 / 2
    IntOp $4 $4 - $2
    IntOp $4 $4 / 2
    System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i r3, i r4, i r1, i r2, i 0x14)'
    SetCtlColors $HWNDPARENT ${TARICHA_TEXT} ${TARICHA_BACK}
    ; A dark title bar, on Windows 11 in the color of the window (as BGR)
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i 0x080B12, i 4)'
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 36, *i 0x8A96A8, i 4)'
  FunctionEnd

  Function TarichaNext
    Pop $0
    SendMessage $HWNDPARENT 0x408 1 0
  FunctionEnd

  Function TarichaStart
    ${If} $PassiveMode = 1
      Abort
    ${EndIf}
    ReadRegStr $8 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $8 == ""
      !insertmacro TarichaPage dark "Install Taricha" "One place for the apps you design, build and draw with."
      !insertmacro TarichaButton "Install"
      ; Not for an update: another folder would leave a second Taricha behind.
      !insertmacro TarichaPut Link 178 339 110 22 "Change folder" $TarichaLink ${TARICHA_QUIET} ${TARICHA_BACK}
      ${NSD_OnClick} $0 TarichaFolder
    ${Else}
      !insertmacro TarichaPage dark "Update Taricha" "Your sessions and settings stay as they are. If Taricha is open, it closes first."
      !insertmacro TarichaButton "Update"
    ${EndIf}
    !insertmacro TarichaPut Label 36 276 244 18 "" $TarichaSmall ${TARICHA_QUIET} ${TARICHA_BACK}
    StrCpy $TarichaPath $0
    ${NSD_AddStyle} $TarichaPath 0x8000   ; a long path gets dots in the middle
    ${NSD_SetText} $TarichaPath "Goes into $INSTDIR"
    IntOp $8 ${ESTIMATEDSIZE} * 1024
    IntOp $8 $8 + 999999
    IntOp $8 $8 / 1000000
    !insertmacro TarichaPut Label 36 295 244 18 "Uses $8 MB" $TarichaSmall ${TARICHA_QUIET} ${TARICHA_BACK}
    ${NSD_SetFocus} $7
    nsDialogs::Show
  FunctionEnd

  Function TarichaFolder
    Pop $0
    nsDialogs::SelectFolderDialog "Choose a folder. Taricha gets a folder of its own in it." "$INSTDIR"
    Pop $0
    ${If} $0 != error
      ${GetFileName} $0 $1
      ${If} $1 != "${PRODUCTNAME}"
        StrCpy $0 "$0\${PRODUCTNAME}"
      ${EndIf}
      StrCpy $INSTDIR $0
      ${NSD_SetText} $TarichaPath "Goes into $INSTDIR"
    ${EndIf}
  FunctionEnd

  ; Over an older Taricha it simply installs, as an update does: Tauri's page that
  ; asks how is passed over in these modes. TarichaFilling switches them off again.
  Function TarichaStartLeave
    ${If} $UpdateMode <> 1
      StrCpy $TarichaDone 1
      StrCpy $UpdateMode 1
    ${EndIf}
    StrCpy $PassiveMode 1
  FunctionEnd

  Page custom TarichaStart TarichaStartLeave
!macroend

!macroundef MUI_PAGE_DIRECTORY
!macro MUI_PAGE_DIRECTORY
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE
!macroend

!macroundef MUI_PAGE_INSTFILES
!macro MUI_PAGE_INSTFILES
  Var TarichaAsked     ; the first page was shown

  Function TarichaFillingPre
    ${If} $TarichaDlg != ""
      StrCpy $TarichaAsked 1
      StrCpy $PassiveMode 0
      ${If} $TarichaDone = 1
        StrCpy $UpdateMode 0
      ${EndIf}
    ${EndIf}
  FunctionEnd

  Function TarichaFilling
    FindWindow $TarichaDlg "#32770" "" $HWNDPARENT
    StrCpy $1 0
    ${Do}
      System::Call 'user32::FindWindowExW(p $TarichaDlg, p r1, p 0, p 0) p.r1'
      ${If} $1 P= 0
        ${ExitDo}
      ${EndIf}
      ShowWindow $1 ${SW_HIDE}
    ${Loop}
    !insertmacro TarichaPx $1 640
    !insertmacro TarichaPx $2 400
    System::Call 'user32::SetWindowPos(p $TarichaDlg, p 0, i 0, i 0, i r1, i r2, i 0x14)'
    SetCtlColors $TarichaDlg ${TARICHA_TEXT} ${TARICHA_BACK}

    ; What is being done, in Tauri's own line: a download can take a while.
    GetDlgItem $5 $TarichaDlg 1006
    !insertmacro TarichaPx $1 36
    !insertmacro TarichaPx $2 340
    !insertmacro TarichaPx $3 244
    !insertmacro TarichaPx $4 18
    System::Call 'user32::SetWindowPos(p r5, p 0, i r1, i r2, i r3, i r4, i 0x54)'
    SendMessage $5 ${WM_SETFONT} $TarichaSmall 1
    SetCtlColors $5 ${TARICHA_QUIET} ${TARICHA_BACK}

    !insertmacro TarichaStatic 0x54000000 36 38 200 48 "0%" $TarichaNumber
    SendMessage $TarichaNumber ${WM_SETFONT} $TarichaBig 1
    !insertmacro TarichaStatic 0x54000000 36 94 240 80 "Taricha is moving in. It's ready when the whole newt is orange." $5
    SendMessage $5 ${WM_SETFONT} $TarichaNormal 1

    !insertmacro TarichaStatic 0x5400000E 284 28 344 344 "" $TarichaColor
    StrCpy $TarichaLevel 0
    Call TarichaShowLevel
    !insertmacro TarichaPicture color 344 344 $6
    SendMessage $TarichaColor ${STM_SETIMAGE} 0 $6
    !insertmacro TarichaStatic 0x5400000E 284 28 344 344 "" $5
    !insertmacro TarichaPicture dark 344 344 $6
    SendMessage $5 ${STM_SETIMAGE} 0 $6
  FunctionEnd

  ; $TarichaLevel is 0 to 1000. The newt itself goes from 335 to 8 of the 344 high picture.
  Function TarichaShowLevel
    Push $0
    Push $1
    Push $2
    Push $3
    !insertmacro TarichaPx $1 344
    !insertmacro TarichaPx $2 335
    !insertmacro TarichaPx $3 327
    IntOp $3 $3 * $TarichaLevel
    IntOp $3 $3 / 1000
    IntOp $2 $2 - $3
    System::Call 'gdi32::CreateRectRgn(i 0, i r2, i r1, i r1) p.r0'
    System::Call 'user32::SetWindowRgn(p $TarichaColor, p r0, i 1)'
    IntOp $1 $TarichaLevel / 10
    SendMessage $TarichaNumber ${WM_SETTEXT} 0 "STR:$1%"
    Pop $3
    Pop $2
    Pop $1
    Pop $0
  FunctionEnd

  ; Rises to $TarichaTo, always at the same speed: a second and a half for all.
  Function TarichaRise
    ${If} ${Silent}
      Return
    ${EndIf}
    ${DoWhile} $TarichaLevel < $TarichaTo
      IntOp $TarichaLevel $TarichaLevel + 10
      Call TarichaShowLevel
      Sleep 15
    ${Loop}
  FunctionEnd

  Page instfiles TarichaFillingPre TarichaFilling
!macroend

; From here on it goes fast, and the line would only show file names.
!macro NSIS_HOOK_PREINSTALL
  GetDlgItem $0 $TarichaDlg 1006
  ShowWindow $0 ${SW_HIDE}
  ; Close an open Taricha as its X does, so its apps go back to the desktop, and
  ; wait until its file is free. Without that Tauri asks to "kill it", and after
  ; Cancel there its window just stands still.
  close_again:
  FindWindow $0 "Tauri Window" "${PRODUCTNAME}"
  ${If} $0 P<> 0
    System::Call 'user32::PostMessageW(p r0, i 0x10, p 0, p 0)'
  ${EndIf}
  StrCpy $1 0
  ${DoWhile} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ClearErrors
    FileOpen $2 "$INSTDIR\${MAINBINARYNAME}.exe" a
    ${IfNot} ${Errors}
      FileClose $2
      ${ExitDo}
    ${EndIf}
    IntOp $1 $1 + 1
    ${If} $1 > 50
      ${If} $PassiveMode = 1
      ${OrIf} ${Silent}
        ${ExitDo}
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Taricha is still open, so it can't be replaced yet. Close Taricha, then click Retry." IDRETRY close_again
      Quit
    ${EndIf}
    Sleep 200
  ${Loop}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  StrCpy $TarichaTo 1000
  Call TarichaRise
  ${IfNot} ${Silent}
    Sleep 350
  ${EndIf}
!macroend

!macroundef MUI_PAGE_FINISH
!macro MUI_PAGE_FINISH
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE

  Function TarichaReady
    ${If} $TarichaAsked <> 1
      Abort
    ${EndIf}
    !insertmacro TarichaPage color "Taricha is ready" "Your apps are where you left them. Nothing in them was changed."
    !insertmacro TarichaButton "Open Taricha"
    !insertmacro TarichaPut Checkbox 36 296 16 18 "Put Taricha on my desktop" $TarichaNormal ${TARICHA_TEXT} ${TARICHA_BACK}
    StrCpy $TarichaDesktop $0
    ${NSD_Check} $TarichaDesktop
    !insertmacro TarichaPut Label 60 294 210 22 "Put Taricha on my desktop" $TarichaNormal ${TARICHA_TEXT} ${TARICHA_BACK}
    ${NSD_AddStyle} $0 ${SS_NOTIFY}
    ${NSD_OnClick} $0 TarichaTick
    ; X closes the setup here without opening Taricha.
    GetDlgItem $0 $HWNDPARENT 2
    EnableWindow $0 1
    System::Call 'user32::GetSystemMenu(p $HWNDPARENT, i 0) p.r0'
    System::Call 'user32::EnableMenuItem(p r0, i 0xF060, i 0)'
    ${NSD_SetFocus} $7
    nsDialogs::Show
  FunctionEnd

  Function TarichaTick
    Pop $0
    SendMessage $TarichaDesktop ${BM_CLICK} 0 0
  FunctionEnd

  Function TarichaReadyLeave
    ${NSD_GetState} $TarichaDesktop $0
    ${If} $0 = ${BST_CHECKED}
      Call CreateOrUpdateDesktopShortcut
    ${EndIf}
    Call RunMainBinary
  FunctionEnd

  ; The window has no Close button of its own, so a failure says so and ends.
  Function .onInstFailed
    ${IfNot} ${Silent}
      MessageBox MB_ICONEXCLAMATION "Taricha couldn't be installed. Close Taricha if it is open, or choose another folder, and start the setup again."
    ${EndIf}
    Quit
  FunctionEnd

  Page custom TarichaReady TarichaReadyLeave
!macroend
