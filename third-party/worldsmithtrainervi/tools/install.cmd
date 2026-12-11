@echo off
rem worldsmith installer: copies worldsmith.dll into the mods folder of every launcher it finds
rem (Darner in each place it keeps its home, VIctory and its forks incl. ReVictory, Larp, VODKA), creating the
rem mods folder when it is missing. Safe to run again to update. Settings live in one place for every
rem launcher (%LOCALAPPDATA%\worldsmith). Nothing else on the PC is changed.
setlocal enabledelayedexpansion
title worldsmith installer
set "DLL=%~dp0worldsmith.dll"
set "PROXY=%~dp0winmm.dll"
echo.
echo   ==============================
echo     worldsmith installer
echo   ==============================
echo.
if not exist "%DLL%" (
  echo   worldsmith.dll was not found next to this file.
  echo   Download worldsmith.dll into the same folder as Install.cmd ^(your Downloads folder^), then run it again.
  echo.
  pause
  exit /b 1
)
set "COUNT=0"
set "FAIL=0"

rem Darner keeps its home in DARNER_HOME, else %LOCALAPPDATA%\darner, else (when that cannot be
rem written) %USERPROFILE%\AppData\LocalLow\darner.
if defined DARNER_HOME if /i not "%DARNER_HOME%"=="%LOCALAPPDATA%\darner" call :mods "%DARNER_HOME%" "Darner (DARNER_HOME)" darner
call :mods "%LOCALAPPDATA%\darner" "Darner" darner
call :mods "%USERPROFILE%\AppData\LocalLow\darner" "Darner (LocalLow)" darner
rem VIctory and the forks that keep their home under another name ending in "victory" (ReVictory: revictory).
for /d %%F in ("%LOCALAPPDATA%\*victory") do call :mods "%%~fF" "%%~nxF"
if exist "%LOCALAPPDATA%\victory-side\" for /d %%F in ("%LOCALAPPDATA%\victory-side\*") do call :mods "%%~fF\victory" "VIctory fork %%~nxF"
call :mods "%LOCALAPPDATA%\larp" "Larp"

rem Larp builds keep larp.exe in a folder of the player's choosing. Found: a folder dragged onto
rem Install.cmd, this folder or the one above it, a folder picked before (remembered in MEM), else
rem the player picks it in a folder window (Cancel: no Larp).
set "MEM=%LOCALAPPDATA%\worldsmith\larp-folders.txt"
set "LARPHIT="
call :cnf "%~1"
call :cnf "%~dp0."
call :cnf "%~dp0.."
if exist "%MEM%" for /f "usebackq delims=" %%L in ("%MEM%") do call :cnf "%%L"
if not defined LARPHIT call :ask

echo.
if "!COUNT!!FAIL!"=="00" (
  echo   No launcher folder was found.
  echo   Start your launcher ^(Darner, VIctory or Larp^) once, close it, then run Install.cmd again.
  echo   Or copy worldsmith.dll by hand into your launcher's mods folder.
  echo   CNF Larp, bandaid or VODKA: run Install.cmd again, answer Y and pick its folder ^(or drag the folder onto Install.cmd^).
) else if not "!FAIL!"=="0" (
  echo   Some copies failed: close the game and the launcher, then run Install.cmd again.
) else (
  echo   Done. Start the game and press F8 to open the menu.
)
echo.
pause
exit /b 0

rem :mods <launcher home> <name>: into <home>\mods when the launcher has been run here.
:mods
if not exist "%~1\" exit /b 0
set "H=%~1"
set "N=%~2"
if not exist "!H!\mods\" mkdir "!H!\mods" 2>nul
copy /y "%DLL%" "!H!\mods\worldsmith.dll" >nul 2>nul
if errorlevel 1 (
  echo   [^^!] Could not copy into !H!\mods ^(game still running?^)
  set /a FAIL+=1
) else (
  echo   [OK] !N!:  !H!\mods\worldsmith.dll
  set /a COUNT+=1
  if "%~3"=="darner" call :darnermods "!H!"
)
exit /b 0

rem :darnermods <Darner home>: Darner v2026.12.08 and later load mods\ only with the line DARNER_MODS=1 in
rem darner-settings.txt; earlier ones load it anyway and keep the line. A new Darner's first start resets the
rem file once (until it holds DARNER_MENU_SETTINGS_VERSION=3) and drops the line: then Install.cmd runs again.
:darnermods
set "DSET=%~1\darner-settings.txt"
set "DV="
for /f %%R in ('powershell -NoProfile -Command "$f = $env:DSET; $n = [char]13 + [char]10; $t = ''; if (Test-Path -LiteralPath $f) { $t = [IO.File]::ReadAllText($f) }; $v3 = $t -match '(?m)^DARNER_MENU_SETTINGS_VERSION=([3-9]|\d\d+)'; if ($t -notmatch '(?m)^DARNER_MODS=1\s*$') { $t = ($t -replace '(?m)^DARNER_MODS=.*(\r?\n)?', '').TrimEnd(); if ($t) { $t += $n }; [IO.File]::WriteAllText($f, $t + 'DARNER_MODS=1' + $n) }; if ($v3) { 'v3' } else { 'old' }"') do set "DV=%%R"
if "!DV!"=="v3" (echo        mods turned on: DARNER_MODS=1 in darner-settings.txt) else if "!DV!"=="old" (
  echo        DARNER_MODS=1 added to darner-settings.txt. Darner v2026.12.08 or newer not started yet?
  echo        Its first start resets that file once: start it once, close it, then run Install.cmd again.
) else echo   [^^!] Could not write !DSET!: add the line DARNER_MODS=1 to it by hand.
exit /b 0

rem :cnf <folder>: when a larp.exe (or bandaid.exe / vodka.exe, larp forks) sits in <folder> (or <folder>\bin),
rem set worldsmith up beside it
rem and remember the folder for the next update.
:cnf
if "%~1"=="" exit /b 0
set "F=%~f1"
rem the same folder reached twice (dragged and remembered): once is enough
if defined DONE if not "!DONE:;%~f1;=!"=="!DONE!" (set "LARPHIT=1"& exit /b 0)
set "HIT="
rem bandaid (a larp fork) has no mods folder and loads winmm.dll from beside bandaid.exe like CNF Larp
for %%E in (larp.exe bandaid.exe vodka.exe) do (
  if exist "!F!\%%E" (call :into "!F!" & set "HIT=1")
  if exist "!F!\bin\%%E" (call :into "!F!\bin" & set "HIT=1")
)
if not defined HIT exit /b 0
set "LARPHIT=1"
set "DONE=!DONE!;!F!;"
if not exist "%LOCALAPPDATA%\worldsmith\" mkdir "%LOCALAPPDATA%\worldsmith" 2>nul
if exist "%MEM%" findstr /l /x /i /c:"!F!" "%MEM%" >nul 2>nul && exit /b 0
>>"%MEM%" echo !F!
exit /b 0

rem :ask: no larp.exe found anywhere. CNF Larp keeps it wherever the player unpacked it: ask whether
rem they play with it, then a folder window until a folder holds larp.exe or they cancel.
:ask
echo.
choice /c YN /n /m "  Do you play with CNF Larp, bandaid (series-x.cmd) or VODKA? [Y/N] "
if not "%errorlevel%"=="1" exit /b 0
echo   A folder window opens: pick your CNF Larp, bandaid or VODKA folder ^(the one with series-x.cmd or vodka.exe^).
:askagain
set "PICK="
for /f "usebackq delims=" %%P in (`powershell -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = 'worldsmith: select your CNF Larp, bandaid or VODKA folder (the one with series-x.cmd or vodka.exe)'; $d.ShowNewFolderButton = $false; $o = New-Object System.Windows.Forms.Form; $o.TopMost = $true; if ($d.ShowDialog($o) -eq 'OK') { $d.SelectedPath }"`) do set "PICK=%%P"
if not defined PICK (echo   No folder picked: skipped.& exit /b 0)
rem larp.exe in it, in its bin\, or one folder down (the zip's own Larp\ folder inside the pick)
call :cnf "!PICK!"
if not defined LARPHIT for /d %%S in ("!PICK!\*") do call :cnf "%%~fS"
if defined LARPHIT exit /b 0
echo   [^^!] !PICK! is not a CNF Larp, bandaid or VODKA folder: no larp.exe, bandaid.exe or vodka.exe in it or its bin folder.
echo       Pick the folder with series-x.cmd or vodka.exe, or Cancel.
goto askagain

rem :into <folder holding larp.exe>: prefer an existing DLL loader's plugin folder (coexist, never
rem clobber it); else drop our own winmm proxy, but never over a winmm.dll that is not ours.
:into
set "B=%~1"
set "LN=CNF Larp"
if exist "%B%\bandaid.exe" set "LN=bandaid"
rem VODKA loads every DLL in mods\ beside vodka.exe, but its zip ships no mods\ folder: make it.
if exist "%B%\vodka.exe" (set "LN=VODKA"& if not exist "%B%\mods\" mkdir "%B%\mods" 2>nul)
rem A LarpCity-style build loads every DLL in its own mods\ folder (beside larp.exe, or at the larp
rem root when larp.exe sits in bin\). Prefer it: native loading, no proxy, cleanest.
set "M="
if exist "%B%\mods\" set "M=%B%\mods"
if not defined M for %%I in ("%B%") do if /i "%%~nxI"=="bin" if exist "%B%\..\mods\" for %%J in ("%B%\..\mods") do set "M=%%~fJ"
if defined M (
  copy /y "%DLL%" "!M!\worldsmith.dll" >nul 2>nul
  if errorlevel 1 ( echo   [^^!] Could not copy into !M! ^(game running?^)& set /a FAIL+=1 ) else ( echo   [OK] larp mods folder:  !M!\worldsmith.dll& set /a COUNT+=1 )
  exit /b 0
)
rem A community winmm proxy loader (e.g. VI-DLL-Loader) makes a DLL_Loader\ folder beside the exe
rem and loads every .dll in DLL_Loader\dlls\. Install worldsmith as one of its plugins.
if exist "%B%\DLL_Loader\" (
  if not exist "%B%\DLL_Loader\dlls\" mkdir "%B%\DLL_Loader\dlls" 2>nul
  copy /y "%DLL%" "%B%\DLL_Loader\dlls\worldsmith.dll" >nul 2>nul
  if errorlevel 1 ( echo   [^^!] Could not copy into %B%\DLL_Loader\dlls ^(game running?^)& set /a FAIL+=1 ) else ( echo   [OK] !LN! ^(via DLL loader^):  %B%\DLL_Loader\dlls\worldsmith.dll& set /a COUNT+=1 )
  exit /b 0
)
rem An existing winmm.dll that is not ours: another loader or a real winmm. Leave it untouched.
if exist "%B%\winmm.dll" (
  call :isours "%B%\winmm.dll"
  if errorlevel 1 (
    echo   [^^!] !LN!: %B%\winmm.dll is already there and is not worldsmith's - left as is.
    echo       It looks like another loader ^(or MFG Unlocker^). Put worldsmith.dll in its own folder instead
    echo       ^(a mods\ or DLL_Loader\dlls\ folder beside the exe^), not over winmm.dll.
    if "!LN!"=="bandaid" echo       bandaid: see https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/wiki/Running-on-bandaid
    set /a FAIL+=1
    exit /b 0
  )
)
if not exist "%PROXY%" exit /b 0
copy /y "%PROXY%" "%B%\winmm.dll" >nul 2>nul
if errorlevel 1 ( echo   [^^!] Could not copy into %B% ^(game running?^)& set /a FAIL+=1 ) else ( echo   [OK] !LN!:  %B%\winmm.dll& set /a COUNT+=1 )
exit /b 0

rem :isours <file>: exit 0 if it is a worldsmith DLL (carries the NOTICE marker), 1 otherwise.
:isours
findstr /m /c:"worldsmith by worldsmithh" "%~1" >nul 2>nul
exit /b %errorlevel%
