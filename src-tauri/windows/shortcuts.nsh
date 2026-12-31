; Update links from earlier packages, including the old versioned shortcuts
; which used a separate .ico. Keep arguments and other user preferences.
!macro MigrateAppLink folder
  ${IfNot} ${FileExists} "${folder}\${PRODUCTNAME}.lnk"
    FindFirst $5 $6 "${folder}\覽得找 Custom Tag Preview v*.lnk"
    ${DoWhile} $6 != ""
      !insertmacro IsShortcutTarget "${folder}\$6" "$INSTDIR\${MAINBINARYNAME}.exe"
      Pop $4
      ${If} $4 = 1
        ${ExitDo}
      ${EndIf}
      FindNext $5 $6
    ${Loop}
    FindClose $5
    ${If} $6 == ""
      StrCpy $6 "${INSTALLNAME}.lnk"
    ${EndIf}
    ${If} ${FileExists} "${folder}\$6"
      !insertmacro IsShortcutTarget "${folder}\$6" "$INSTDIR\${MAINBINARYNAME}.exe"
      Pop $4
      ${If} $4 = 1
        ClearErrors
        Rename "${folder}\$6" "${folder}\${PRODUCTNAME}.lnk"
        ${IfNot} ${Errors}
          !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
          ${If} $0 P<> 0
            ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
            ${If} $1 P<> 0
              ${IPersistFile::Load} $1 '("${folder}\${PRODUCTNAME}.lnk", ${STGM_READWRITE}).r2'
              ${If} $2 = 0
                ${IShellLink::SetIconLocation} $0 '(w "$INSTDIR\${MAINBINARYNAME}.exe", 0)'
                ${IPersistFile::Save} $1 '("${folder}\${PRODUCTNAME}.lnk",1)'
              ${EndIf}
              ${IUnknown::Release} $1 ""
            ${EndIf}
            ${IUnknown::Release} $0 ""
          ${EndIf}
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ClearErrors
!macroend
