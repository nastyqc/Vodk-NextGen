@echo off
setlocal
cd /d "%~dp0"

set "LARP_DATA_DIR=%~dp0Data"
set "LARP_CACHE_DIR=%~dp0Cache"
set "WORLDSMITH_DATA_DIR=%~dp0Settings\WorldSmith"

set "NEXTGEN_MEMORY=1"
set "NEXTGEN_RESIDENCY=1"
set "NEXTGEN_STORAGE_INDEX=1"
set "NEXTGEN_ADAPTIVE_STREAMING=1"

set "NEXTGEN_NATIVE_CACHE=0"
set "NEXTGEN_NATIVE_GDEFLATE=0"
set "NEXTGEN_NATIVE_CACHE_DIR="
set "NEXTGEN_EXACT_QUAD_VARIANTS=0"

set "NEXTGEN_SMART_PIPELINES=1"
set "NEXTGEN_RANKED_PIPELINES=1"
set "NEXTGEN_ADAPTIVE_PIPELINE_WORKERS=1"
set "NEXTGEN_PREDICTIVE_PIPELINES=1"
set "NEXTGEN_CPU_PIPELINE_WORKERS=1"
set "NEXTGEN_V3_PACING=0"

set "RUST_LOG=info"
set "LARP_MEM_LOG=1"

if not exist "%~dp0Settings\WorldSmith" mkdir "%~dp0Settings\WorldSmith"

if not exist "%~dp0Engine\vodka.exe" (
    echo Engine not installed.
    pause
    exit /b 1
)

start "" "%~dp0Vodk NextGen.exe"
endlocal
