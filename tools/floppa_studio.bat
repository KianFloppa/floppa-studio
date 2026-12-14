@echo off
color 0A
title Floppa Studio setup v1.1
rem Floppa Studio setup v1.1: installs or updates Floppa Studio in Documents\FloppaStudio and can bring your OBS setup over.
rem Lives in Documents\CLAUDE AI CONSOLE and updates itself from floppastudio.pages.dev.
rem Source: https://github.com/KianFloppa/floppa-studio (tools/floppa_studio.bat, copied to updates/ by tools/build_site.py)
setlocal EnableExtensions
set "VER=1.1"
set "CONSOLE=%USERPROFILE%\Documents\CLAUDE AI CONSOLE"
set "DEST=%USERPROFILE%\Documents\FloppaStudio"
set "SITE=https://floppastudio.pages.dev"
set "REPO=https://github.com/KianFloppa/floppa-studio"
set "TMPD=%TEMP%\floppastudio_setup"
echo ==================================================
echo   FLOPPA STUDIO SETUP v%VER%
echo   install, update, bring your OBS setup over
echo ==================================================
if not exist "%CONSOLE%\" mkdir "%CONSOLE%"

rem --- first run from somewhere else (for example Downloads): move into CLAUDE AI CONSOLE ---
if /i not "%~dp0"=="%CONSOLE%\" (
  copy /y "%~f0" "%CONSOLE%\floppa_studio.bat" >nul
  echo Put this script into %CONSOLE%. Starting it from there...
  start "" "%CONSOLE%\floppa_studio.bat"
  exit /b
)

rem --- update myself from the website ---
del "%TEMP%\floppa_studio_new.bat" >nul 2>&1
curl -fsSL "%SITE%/floppa_studio.bat" -o "%TEMP%\floppa_studio_new.bat" >nul 2>&1
if exist "%TEMP%\floppa_studio_new.bat" (
  fc /b "%TEMP%\floppa_studio_new.bat" "%~f0" >nul 2>&1 || (
    echo Updating myself to the newest version...
    copy /y "%TEMP%\floppa_studio_new.bat" "%CONSOLE%\floppa_studio.bat" >nul
    start "" "%CONSOLE%\floppa_studio.bat"
    exit /b
  )
)

rem --- newest version ---
set "LATEST="
set "SHA="
for /f "usebackq tokens=1,2" %%A in (`powershell -NoProfile -Command "try { $r = Invoke-RestMethod '%SITE%/release.json'; $r.version + ' ' + $r.sha256 } catch { '' }"`) do (
  set "LATEST=%%A"
  set "SHA=%%B"
)
if not defined LATEST (
  echo Could not read %SITE%/release.json. Check your internet connection and try again.
  pause
  exit /b 1
)
set "HAVE=none"
if exist "%DEST%\floppa-version.txt" set /p HAVE=<"%DEST%\floppa-version.txt"
echo Folder:    %DEST%
echo Installed: %HAVE%
echo Newest:    %LATEST%
echo.
if "%HAVE%"=="%LATEST%" (
  echo Floppa Studio is up to date.
  goto :obssetup
)

:checkrun
powershell -NoProfile -Command "if (Get-Process FloppaStudio,obs64 -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '%DEST%\*' }) { exit 1 }"
if errorlevel 1 (
  echo Floppa Studio is running. Close it, then press a key.
  pause >nul
  goto :checkrun
)

if exist "%TMPD%" rmdir /s /q "%TMPD%"
mkdir "%TMPD%"
echo Downloading Floppa Studio %LATEST% ...
curl -fL --progress-bar "%REPO%/releases/download/v%LATEST%/FloppaStudio-windows-x64.zip" -o "%TMPD%\fs.zip"
if errorlevel 1 (
  echo The download failed. Nothing was changed. Check your internet connection and try again.
  pause
  exit /b 1
)
set "GOT="
for /f %%H in ('powershell -NoProfile -Command "(Get-FileHash -LiteralPath '%TMPD%\fs.zip' -Algorithm SHA256).Hash.ToLower()"') do set "GOT=%%H"
if /i not "%GOT%"=="%SHA%" (
  echo The download does not match the official file. Nothing was changed.
  rmdir /s /q "%TMPD%"
  pause
  exit /b 1
)
echo Download checked: SHA-256 matches.
echo Unpacking...
powershell -NoProfile -Command "Expand-Archive -LiteralPath '%TMPD%\fs.zip' -DestinationPath '%TMPD%\x' -Force"
if errorlevel 1 (
  echo Unpacking failed. Nothing was changed.
  pause
  exit /b 1
)
if not exist "%DEST%\" mkdir "%DEST%"
rem program folders are replaced, your settings in config\ are never touched
for /d %%D in ("%TMPD%\x\*") do (
  if /i not "%%~nxD"=="config" robocopy "%%D" "%DEST%\%%~nxD" /MIR /NFL /NDL /NJH /NJS /NP >nul
)
robocopy "%TMPD%\x" "%DEST%" /NFL /NDL /NJH /NJS /NP >nul
>"%DEST%\floppa-version.txt" echo %LATEST%
rmdir /s /q "%TMPD%"
color 0A
echo Floppa Studio %LATEST% is installed in %DEST%.

:obssetup
if exist "%DEST%\config\obs-studio\basic\profiles\" goto :shortcut
if not exist "%APPDATA%\obs-studio\basic\" goto :shortcut
echo.
echo Bring your OBS setup over? Your profiles, scenes, Aitum outputs and settings are
echo copied from %APPDATA%\obs-studio into Floppa Studio. Your OBS stays exactly as it is.
echo Stream keys are copied too; they stay on this PC.
choice /c YN /m "Copy now"
if errorlevel 2 goto :shortcut
robocopy "%APPDATA%\obs-studio" "%DEST%\config\obs-studio" /E /XD logs crashes updates profiler_data obs-browser .sentinel plugin_manager /XF *.bak /NFL /NDL /NJH /NJS /NP >nul
echo Copied.

:shortcut
color 0A
set "EXE=%DEST%\bin\64bit\FloppaStudio.exe"
if not exist "%EXE%" set "EXE=%DEST%\bin\64bit\obs64.exe"
rem an existing desktop shortcut is kept pointing at the current exe (the exe was renamed in 0.2.0)
for /f "usebackq delims=" %%D in (`powershell -NoProfile -Command "[Environment]::GetFolderPath('Desktop')"`) do set "DESK=%%D"
if exist "%DESK%\Floppa Studio.lnk" goto :mklnk
echo.
choice /c YN /m "Make a desktop shortcut"
if errorlevel 2 goto :startit
:mklnk
powershell -NoProfile -Command "$s = (New-Object -ComObject WScript.Shell).CreateShortcut('%DESK%\Floppa Studio.lnk'); $s.TargetPath = '%EXE%'; $s.WorkingDirectory = '%DEST%\bin\64bit'; $s.IconLocation = '%EXE%,0'; $s.Description = 'Floppa Studio'; $s.Save()"

:startit
color 0A
echo.
choice /c YN /m "Start Floppa Studio now"
if errorlevel 2 exit /b 0
start "" /d "%DEST%\bin\64bit" "%EXE%"
exit /b 0
