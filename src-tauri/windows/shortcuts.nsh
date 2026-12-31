; Keep existing arguments, working directory and other user preferences.
; IsShortcutTarget modifies $0..$3. $4 = owned, $8 = needs a target update.
!macro CheckAppLink path
  StrCpy $8 0
  !insertmacro IsShortcutTarget "${path}" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $4
  ${If} $4 != 1
  ${AndIf} $OldMainBinaryName != ""
  ${AndIf} $OldMainBinaryName != "${MAINBINARYNAME}.exe"
    !insertmacro IsShortcutTarget "${path}" "$INSTDIR\$OldMainBinaryName"
    Pop $4
    StrCpy $8 $4
  ${EndIf}
!macroend

; $9 = folder, $7 = first matching file. Ignore links to other applications.
!macro FindAppLink pattern
  ${If} $7 == ""
    FindFirst $5 $6 "$9\${pattern}"
    ${If} $5 != ""
      ${DoWhile} $6 != ""
        !insertmacro CheckAppLink "$9\$6"
        ${If} $4 = 1
          StrCpy $7 $6
          ${ExitDo}
        ${EndIf}
        FindNext $5 $6
      ${Loop}
      FindClose $5
    ${EndIf}
  ${EndIf}
!macroend

Function MigrateAppLink
  Pop $9
  ${If} ${FileExists} "$9\${SHORTCUTNAME}"
    ; Refresh our own icon on repair, leaving unrelated links untouched.
    !insertmacro CheckAppLink "$9\${SHORTCUTNAME}"
    ${If} $4 != 1
      ClearErrors
      Return
    ${EndIf}
  ${Else}
    StrCpy $7 ""
    !insertmacro FindAppLink "${PRODUCTNAME} FileOverlord v*.lnk"
    !insertmacro FindAppLink "${PRODUCTNAME}.lnk"
    !insertmacro FindAppLink "${PRODUCTNAME} v*.lnk"
    !insertmacro FindAppLink "覽得找 Custom Tag Preview v*.lnk"
    !insertmacro FindAppLink "${INSTALLNAME}.lnk"
    ${If} $7 == ""
      ClearErrors
      Return
    ${EndIf}
    ClearErrors
    Rename "$9\$7" "$9\${SHORTCUTNAME}"
    ${If} ${Errors}
      ClearErrors
      Return
    ${EndIf}
    ; Tell Explorer both names before saving the new icon. OneDrive desktops
    ; can otherwise retain a second, nonfunctional entry for the old path.
    ; SHCNE_RENAMEITEM, SHCNF_PATHW | SHCNF_FLUSH
    System::Call 'shell32::SHChangeNotify(i 0x1, i 0x1005, w "$9\$7", w "$9\${SHORTCUTNAME}")'
  ${EndIf}

  ; Legacy links may use a separate .ico. Refresh only after loading the link.
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("$9\${SHORTCUTNAME}", ${STGM_READWRITE}).r2'
      ${If} $2 = 0
        ${If} $8 = 1
          ${IShellLink::SetPath} $0 '(w "$INSTDIR\${MAINBINARYNAME}.exe")'
        ${EndIf}
        ${IShellLink::SetIconLocation} $0 '(w "$INSTDIR\FileOverlord.ico", 0)'
        ${IPersistFile::Save} $1 '("$9\${SHORTCUTNAME}",1)'
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
  ; SHCNE_UPDATEITEM, SHCNF_PATHW | SHCNF_FLUSHNOWAIT
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x2005, w "$9\${SHORTCUTNAME}", p 0)'
  ClearErrors
FunctionEnd

!macro RemoveAppLink folder
  !insertmacro IsShortcutTarget "${folder}\${SHORTCUTNAME}" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $4
  ${If} $4 = 1
    !insertmacro UnpinShortcut "${folder}\${SHORTCUTNAME}"
    Delete "${folder}\${SHORTCUTNAME}"
  ${EndIf}
!macroend
