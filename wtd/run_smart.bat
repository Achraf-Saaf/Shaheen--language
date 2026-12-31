@echo off
chcp 65001 >nul 2>&1
title Shaheen - SMART MODE (Receptionist + Engineer)
set PYTHONIOENCODING=utf-8
set PYTHONUTF8=1
:: qwen3-30b-a3b MoE (3B active) - NUM_GPU=90 keeps the 3B-active layers on
:: the 6 GB card while the routed-expert table stays in RAM.
set OLLAMA_NUM_GPU=90
:: B12: force the legacy console host so RTL runs render correctly with the
:: bidi marks our printer emits. Windows Terminal mangles them.
set WT_SESSION=
cd /d "%~dp0"
echo.
echo  ============================================
echo   SHAHEEN - SMART MODE
echo   Receptionist 4B (dialog) + Engineer 30B (build)
echo   One model in RAM at a time - full unload on exit
echo  ============================================
echo.
python smart_mode.py %*
echo.
echo  Done. VRAM released.
pause
