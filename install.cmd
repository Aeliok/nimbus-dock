@echo off
rem Installs Nimbus for this user and starts it. No administrator rights needed.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install-rust.ps1"
if errorlevel 1 (pause & exit /b 1)
start "" "%LOCALAPPDATA%\Programs\Nimbus\Nimbus.exe"
