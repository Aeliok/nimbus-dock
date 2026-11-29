@echo off
cd /d "%~dp0"
echo Installo le dipendenze...
call npm install || goto :err

rem winCodeSign contiene symlink macOS che Windows non crea senza privilegi:
rem lo estraggo a mano ignorando quei file, cosi' electron-builder lo trova gia' pronto.
set "WCS=%LOCALAPPDATA%\electron-builder\Cache\winCodeSign"
if not exist "%WCS%\winCodeSign-2.6.0\rcedit-x64.exe" (
  echo Preparo winCodeSign...
  if not exist "%WCS%" mkdir "%WCS%"
  powershell -NoProfile -Command "Invoke-WebRequest 'https://github.com/electron-userland/electron-builder-binaries/releases/download/winCodeSign-2.6.0/winCodeSign-2.6.0.7z' -OutFile '%WCS%\wcs.7z'" || goto :err
  "node_modules\7zip-bin\win\x64\7za.exe" x -y -bd "%WCS%\wcs.7z" "-o%WCS%\winCodeSign-2.6.0" >nul
  del "%WCS%\wcs.7z"
  if not exist "%WCS%\winCodeSign-2.6.0\rcedit-x64.exe" goto :err
)

echo Creo l'installer...
call npm run dist || goto :err
echo.
echo Fatto: dist\Nimbus-Setup.exe
start "" "%~dp0dist"
pause
exit /b 0
:err
echo Qualcosa e' andato storto, controlla i messaggi sopra.
pause
exit /b 1
