@echo off
rem Double-click to install. Arguments are passed through to install.ps1.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
pause
