Unicode True
Name "LensLink"
OutFile "LensLink-Setup.exe"
InstallDir "$PROGRAMFILES64\LensLink"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
!include "x64.nsh"
!include "LogicLib.nsh"
!define CLASS "Software\Classes\CLSID\{9444F632-0A5D-46C5-B901-C06D469A1E21}"
!define REMOVE "Software\Microsoft\Windows\CurrentVersion\Uninstall\LensLink"
!ifndef BIN
!define BIN "target\release"
!endif
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Function .onInit
    SetRegView 64
    ReadRegStr $0 HKLM "Software\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
    ${IfNot} ${RunningX64}
    ${OrIf} $0 < 22000
        MessageBox MB_ICONSTOP "LensLink requires 64-bit Windows 11."
        Abort
    ${EndIf}
    IfFileExists "$INSTDIR\Uninstall.exe" 0 done
        MessageBox MB_ICONSTOP "Remove the installed copy of LensLink from Settings before reinstalling."
        Abort
    done:
FunctionEnd

Section "LensLink"
    SetShellVarContext all
    SetRegView 64
    SetOutPath "$INSTDIR"
    File "${BIN}\lenslink.exe"
    File "${BIN}\lenscamera.dll"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    WriteRegStr HKLM "${REMOVE}" "DisplayName" "LensLink"
    WriteRegStr HKLM "${REMOVE}" "DisplayVersion" "0.1.0"
    WriteRegStr HKLM "${REMOVE}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKLM "${CLASS}" "" "LensLink Camera"
    WriteRegStr HKLM "${CLASS}\InprocServer32" "" "$INSTDIR\lenscamera.dll"
    WriteRegStr HKLM "${CLASS}\InprocServer32" "ThreadingModel" "Both"
    DetailPrint "Registering the LensLink virtual camera"
    ClearErrors
    ExecWait '"$INSTDIR\lenslink.exe" --install' $1
    IfErrors failed
    IntCmp $1 0 success failed failed
    failed:
        MessageBox MB_ICONSTOP "Camera registration failed. Check Windows camera permissions. Remove LensLink from Settings before retrying."
        SetErrorLevel 1
        Abort
    success:
        WriteRegDWORD HKLM "${REMOVE}" "CameraInstalled" 1
        CreateShortcut "$SMPROGRAMS\LensLink.lnk" "$INSTDIR\lenslink.exe"
SectionEnd

Section "Uninstall"
    SetShellVarContext all
    SetRegView 64
    ReadRegDWORD $0 HKLM "${REMOVE}" "CameraInstalled"
    ${If} $0 == 1
        ClearErrors
        ExecWait '"$INSTDIR\lenslink.exe" --remove' $1
        IfErrors failed
        IntCmp $1 0 remove failed failed
        failed:
            MessageBox MB_ICONSTOP "Close apps using the camera and try removing LensLink again."
            Abort
    ${EndIf}
    remove:
        DeleteRegKey HKLM "${CLASS}"
        DeleteRegKey HKLM "${REMOVE}"
        Delete "$SMPROGRAMS\LensLink.lnk"
        Delete /REBOOTOK "$INSTDIR\lenscamera.dll"
        Delete /REBOOTOK "$INSTDIR\lenslink.exe"
        Delete "$INSTDIR\Uninstall.exe"
        RMDir /REBOOTOK "$INSTDIR"
        IfRebootFlag 0 +2
        MessageBox MB_OK "Restart Windows to finish removing camera files."
SectionEnd
