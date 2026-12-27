# Removes Nimbus as installed by install.ps1. It closes first, which puts the Windows taskbar back. The settings in %APPDATA%\Nimbus stay.
$Dir = Split-Path $PSScriptRoot
if (-not (Test-Path "$Dir\Nimbus.exe") -or -not (Test-Path "$Dir\resources\helper\NimbusHelper.exe")) { exit 1 } # not an installed copy: nothing is touched
Start-Process "$Dir\Nimbus.exe" '--quit'
for ($i = 0; $i -lt 60; $i++) { if (-not (Get-Process Nimbus, NimbusHelper -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$Dir\*" })) { break }; Start-Sleep -Milliseconds 250 }
Unregister-ScheduledTask -TaskName Nimbus -Confirm:$false -ErrorAction SilentlyContinue
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'com.aeliok.nimbus' -ErrorAction SilentlyContinue
Remove-Item "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Nimbus.lnk" -ErrorAction SilentlyContinue
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Nimbus' -Recurse -ErrorAction SilentlyContinue
Set-Location $env:TEMP
Remove-Item $Dir -Recurse -Force
