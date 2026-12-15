@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" -Uninstall
if errorlevel 11 pause & exit /b 1
if errorlevel 10 exit /b 10
if errorlevel 1 pause & exit /b 1
if not errorlevel 0 pause & exit /b 1
