Unicode True
Name "LensLink"
OutFile "LensLink-Setup.exe"
InstallDir "$PROGRAMFILES64\LensLink"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
!include "x64.nsh"
!include "LogicLib.nsh"
!define CLASS "Software\Classes\CLSID\{9444F632-0A5D-46C5-B901-C06D469A1E21}"
!define DSHOW "Software\Classes\CLSID\{4235BE95-15CA-43BC-9316-1A956DA56F7E}"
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
    ReadRegDWORD $1 HKLM "${REMOVE}" "CameraInstalled"
    StrCmp $1 "1" 0 done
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
    WriteRegStr HKLM "${REMOVE}" "Backend" "MediaFoundation"
    WriteRegStr HKLM "${REMOVE}" "DisplayName" "LensLink"
    WriteRegStr HKLM "${REMOVE}" "DisplayVersion" "0.1.1"
    WriteRegStr HKLM "${REMOVE}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    ClearErrors
    WriteRegStr HKLM "${CLASS}" "" "LensLink Camera"
    WriteRegStr HKLM "${CLASS}\InprocServer32" "" "$INSTDIR\lenscamera.dll"
    WriteRegStr HKLM "${CLASS}\InprocServer32" "ThreadingModel" "Both"
    IfErrors registry_failed
    DetailPrint "Registering the LensLink virtual camera"
    ExecWait '"$INSTDIR\lenslink.exe" --install --quiet' $1
    IfErrors launch_failed
    IntCmp $1 0 success compatibility compatibility
    compatibility:
        DetailPrint "Windows Media Foundation registration failed. Trying DirectShow."
        WriteRegStr HKLM "${DSHOW}" "" "LensLink DirectShow Camera"
        WriteRegStr HKLM "${DSHOW}\InprocServer32" "" "$INSTDIR\lenscamera.dll"
        WriteRegStr HKLM "${DSHOW}\InprocServer32" "ThreadingModel" "Both"
        IfErrors registry_failed
        StrCpy $2 ""
        IfSilent 0 +2
        StrCpy $2 "--quiet"
        ExecWait '"$INSTDIR\lenslink.exe" --install-dshow $2' $1
        IfErrors launch_failed
        IntCmp $1 0 dshow_success failed failed
    dshow_success:
        WriteRegStr HKLM "${REMOVE}" "Backend" "DirectShow"
        MessageBox MB_OK "Installed LensLink in DirectShow compatibility mode. Choose LensLink in a 64-bit DirectShow app such as OBS. Windows Camera may omit it." /SD IDOK
        Goto success
    registry_failed:
        MessageBox MB_ICONSTOP "Windows could not save the camera DLL registration. Check administrator approval." /SD IDOK
        Goto abort_install
    launch_failed:
        MessageBox MB_ICONSTOP "Windows could not launch the LensLink registration helper." /SD IDOK
        Goto abort_install
    failed:
        IntCmp $1 1 abort_install native_error native_error
    native_error:
        IntFmt $3 "0x%08X" $1
        MessageBox MB_ICONSTOP "The registration helper exited with Windows status $3. Check that Windows Media Foundation is installed." /SD IDOK
    abort_install:
        DetailPrint "Setup incomplete. You can run this installer again."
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
        StrCpy $2 ""
        IfSilent 0 +2
        StrCpy $2 "--quiet"
        ClearErrors
        ReadRegStr $3 HKLM "${REMOVE}" "Backend"
        ${If} $3 == "DirectShow"
            ExecWait '"$INSTDIR\lenslink.exe" --remove-dshow $2' $1
        ${Else}
            ExecWait '"$INSTDIR\lenslink.exe" --remove $2' $1
        ${EndIf}
        IfErrors failed
        IntCmp $1 0 remove failed failed
        failed:
            MessageBox MB_ICONSTOP "Close apps using the camera and try removing LensLink again."
            Abort
    ${EndIf}
    remove:
        DeleteRegKey HKLM "${DSHOW}"
        DeleteRegKey HKLM "${CLASS}"
        DeleteRegKey HKLM "${REMOVE}"
        Delete "$SMPROGRAMS\LensLink.lnk"
        Delete /REBOOTOK "$INSTDIR\lenscamera.dll"
        Delete /REBOOTOK "$INSTDIR\lenslink.exe"
        Delete "$INSTDIR\LensLink-Setup.log"
        Delete "$INSTDIR\Uninstall.exe"
        RMDir /REBOOTOK "$INSTDIR"
        IfRebootFlag 0 +2
        MessageBox MB_OK "Restart Windows to finish removing camera files."
SectionEnd
