@echo off
cd /d "%~dp0"
echo Installing dependencies...
call npm install || goto :err

rem winCodeSign contains macOS symlinks that Windows can't create without privileges:
rem extract it by hand skipping those files, so electron-builder finds it ready.
set "WCS=%LOCALAPPDATA%\electron-builder\Cache\winCodeSign"
if not exist "%WCS%\winCodeSign-2.6.0\rcedit-x64.exe" (
  echo Preparing winCodeSign...
  if not exist "%WCS%" mkdir "%WCS%"
  powershell -NoProfile -Command "Invoke-WebRequest 'https://github.com/electron-userland/electron-builder-binaries/releases/download/winCodeSign-2.6.0/winCodeSign-2.6.0.7z' -OutFile '%WCS%\wcs.7z'" || goto :err
  "node_modules\7zip-bin\win\x64\7za.exe" x -y -bd "%WCS%\wcs.7z" "-o%WCS%\winCodeSign-2.6.0" >nul
  del "%WCS%\wcs.7z"
  if not exist "%WCS%\winCodeSign-2.6.0\rcedit-x64.exe" goto :err
)

echo Compiling the helper...
"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:exe /optimize+ /r:System.Data.dll /r:System.Drawing.dll /out:helper\NimbusHelper.exe helper\NimbusHelper.cs || goto :err

echo Building the installer...
call npm run dist || goto :err
echo.
echo Done: dist\Nimbus-Setup.exe
start "" "%~dp0dist"
pause
exit /b 0
:err
echo Something went wrong, check the messages above.
pause
exit /b 1
