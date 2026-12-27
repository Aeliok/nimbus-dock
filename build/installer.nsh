# Added to the installer and uninstaller that electron-builder makes
!include "getProcessInfo.nsh"
Var pid

# When Nimbus closes, its helper stays a moment longer: it gives the taskbar and the notification banners back to Windows,
# then ends by itself. Its file can only be replaced after that
!macro customCheckAppRunning
  !insertmacro _CHECK_APP_RUNNING
  StrCpy $R1 0
  ${DoWhile} $R1 < 20
    !insertmacro FIND_PROCESS "NimbusHelper.exe" $R0
    ${If} $R0 != 0
      ${ExitDo}
    ${EndIf}
    Sleep 500
    IntOp $R1 $R1 + 1
  ${Loop}
!macroend

# the sign-in task Nimbus makes for itself (main.js setAutostart); not when an update takes the old version away
!macro customUnInstall
  ${IfNot} ${isUpdated}
    nsExec::Exec 'schtasks /Delete /TN Nimbus /F'
    Pop $R0
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "com.aeliok.nimbus"
  ${EndIf}
!macroend
