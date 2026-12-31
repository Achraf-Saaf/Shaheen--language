@echo off
rem Runs SMART MODE (Receptionist + Engineer) with PowerShell for best Arabic/RTL rendering.
setlocal
cd /d "%~dp0"
set "PYTHONUTF8=1"
set "PYTHONIOENCODING=utf-8"
set "OLLAMA_NUM_GPU=90"

where powershell.exe >nul 2>&1
if errorlevel 1 (
    echo PowerShell not found - running in this window instead.
    python smart_mode.py %*
    goto :eof
)

powershell -NoProfile -ExecutionPolicy Bypass -Command "$env:PYTHONUTF8='1'; $env:PYTHONIOENCODING='utf-8'; $env:OLLAMA_NUM_GPU='90'; chcp 65001 | Out-Null; python smart_mode.py %*"
endlocal

