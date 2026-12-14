@echo off
setlocal EnableExtensions
color 0A
set "VERSION=1.3"
set "SELF_URL=https://floppastudio.pages.dev/floppa_studio_build.bat"
title Floppa Studio local build v%VERSION%

rem Builds Floppa Studio on this PC from the public source (github.com/KianFloppa/floppa-studio), same script as
rem the cloud build. Everything lives in C:\FloppaStudioBuild; option 2 removes all of it again.
rem The official release still comes from the cloud build (its download and SHA-256 match the public build log).

set "ROOT=C:\FloppaStudioBuild"
set "VS=%ROOT%\BuildTools"
set "TOOLS=%ROOT%\tools"
set "SRC=%ROOT%\src"
set "WORK=%ROOT%\w"
set "OUTDIR=%USERPROFILE%\Downloads"

rem --- 0. Update this script first --------------------------------------------------------------------------------
if /i "%~1"=="--updated" goto menu
echo Checking for a new version of this script...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$t = Join-Path $env:TEMP 'floppa_studio_build_new.bat';" ^
  "try { Invoke-WebRequest -UseBasicParsing '%SELF_URL%' -OutFile $t -TimeoutSec 15 } catch { exit 1 };" ^
  "$v = (Select-String -Path $t -Pattern '^set \"VERSION=(.+)\"' | Select-Object -First 1).Matches.Groups[1].Value;" ^
  "if ($v -and $v -ne '%VERSION%') { Write-Host ('New version ' + $v + ' found, updating...'); exit 2 } else { exit 0 }"
if errorlevel 2 (
  start "" powershell -NoProfile -WindowStyle Hidden -Command "Start-Sleep -Seconds 1; Copy-Item -Force (Join-Path $env:TEMP 'floppa_studio_build_new.bat') '%~f0'; Start-Process cmd.exe -ArgumentList '/c', '\"%~f0\" --updated'"
  exit /b
)

:menu
cls
echo.
echo   Floppa Studio local build  v%VERSION%
echo   =====================================
echo.
echo   1  Build Floppa Studio on this PC
echo   2  Remove everything this script installed or downloaded
echo   3  Exit
echo.
set "CHOICE="
set /p "CHOICE=  Choose 1, 2 or 3: "
if "%CHOICE%"=="1" goto build
if "%CHOICE%"=="2" goto remove
if "%CHOICE%"=="3" exit /b
goto menu

rem --- 1. Build -----------------------------------------------------------------------------------------------------
:build
for /f %%F in ('powershell -NoProfile -Command "[math]::Floor((Get-PSDrive C).Free / 1GB)"') do set "FREEGB=%%F"
if %FREEGB% LSS 30 (
  echo.
  echo   Only %FREEGB% GB free on C:. The build needs about 30 GB while it runs. Free some space first.
  pause
  goto menu
)
if not exist "%ROOT%" mkdir "%ROOT%"
for /f %%S in ('powershell -NoProfile -Command "[int][double]::Parse((Get-Date -UFormat %%s))"') do set "START=%%S"

powershell -NoProfile -Command "$w = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'; $ok = (Test-Path $w) -and ((& $w -all -products * -path '%VS%' -property isComplete) -eq '1') -and (Get-ChildItem '%VS%\VC\Tools\MSVC\14.44*\atlmfc\include\atlbase.h' -ErrorAction SilentlyContinue); if ($ok) { exit 0 } else { exit 1 }"
if errorlevel 1 (
  echo.
  echo   Step 1/5: Visual Studio 2026 Build Tools ^(first time only, about 4 GB download^)
  echo   Windows asks for admin rights once. Installing into %VS%
  rem a half-finished install the Visual Studio Installer doesn't know about: start clean
  rem the folder was written with admin rights, so it is deleted with admin rights too
  if exist "%VS%" powershell -NoProfile -Command "Start-Process cmd.exe -ArgumentList '/c rmdir /s /q \"%VS%\"' -Verb RunAs -Wait -WindowStyle Hidden"
  if exist "%VS%" (
    echo   Could not delete the old half-finished install. Say yes to the admin prompt and choose 1 again.
    goto failed
  )
  echo   The installer first shows "Getting the Visual Studio Installer ready". That can take a few minutes:
  echo   do not close it, it closes by itself when everything is installed.
  powershell -NoProfile -Command "Invoke-WebRequest -UseBasicParsing 'https://aka.ms/vs/18/stable/vs_buildtools.exe' -OutFile '%ROOT%\vs_buildtools.exe'"
  if errorlevel 1 goto failed
  powershell -NoProfile -Command ^
    "$a = '--installPath \"%VS%\" --add Microsoft.VisualStudio.Workload.VCTools --add Microsoft.VisualStudio.Component.VC.14.44.17.14.x86.x64 --add Microsoft.VisualStudio.Component.VC.14.44.17.14.ATL --add Microsoft.VisualStudio.Component.Windows11SDK.26100 --passive --wait --norestart --nocache';" ^
    "$p = Start-Process -FilePath '%ROOT%\vs_buildtools.exe' -ArgumentList $a -Verb RunAs -Wait -PassThru;" ^
    "if ($p.ExitCode -notin 0, 3010) { exit 1 }"
  if errorlevel 1 goto failed
  powershell -NoProfile -Command "$w = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'; $ok = (Test-Path $w) -and ((& $w -all -products * -path '%VS%' -property isComplete) -eq '1') -and (Get-ChildItem '%VS%\VC\Tools\MSVC\14.44*\atlmfc\include\atlbase.h' -ErrorAction SilentlyContinue); if ($ok) { exit 0 } else { exit 1 }"
  if errorlevel 1 (
    echo   The Build Tools install did not finish ^(was the admin prompt or the installer window closed?^). Choose 1 again.
    goto failed
  )
) else (
  echo   Step 1/5: Build Tools already installed
)

echo   Step 2/5: CMake and Git ^(portable, in %TOOLS%^)
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ErrorActionPreference = 'Stop'; $h = @{ 'User-Agent' = 'floppa-studio-build' };" ^
  "function Get-Tool($repo, $pattern, $dir) { if (Test-Path $dir) { return }" ^
  "  $r = Invoke-RestMethod -Headers $h ('https://api.github.com/repos/' + $repo + '/releases/latest');" ^
  "  $a = $r.assets | Where-Object { $_.name -like $pattern } | Select-Object -First 1;" ^
  "  $z = Join-Path $env:TEMP $a.name; Invoke-WebRequest -UseBasicParsing $a.browser_download_url -OutFile $z;" ^
  "  Expand-Archive $z $dir -Force; Remove-Item $z }" ^
  "Get-Tool 'Kitware/CMake' 'cmake-*-windows-x86_64.zip' '%TOOLS%\cmake';" ^
  "Get-Tool 'git-for-windows/git' 'MinGit-*-64-bit.zip' '%TOOLS%\git'"
if errorlevel 1 goto failed
for /d %%D in ("%TOOLS%\cmake\cmake-*") do set "CMAKEBIN=%%D\bin"
set "PATH=%CMAKEBIN%;%TOOLS%\git\cmd;%PATH%"
rem keep git settings of this build away from your own git setup
set "GIT_CONFIG_GLOBAL=%ROOT%\gitconfig"
set "FLOPPA_VS_INSTANCE=%VS%"

echo   Step 3/5: Floppa Studio source
if exist "%SRC%" rmdir /s /q "%SRC%"
git clone --depth 1 https://github.com/KianFloppa/floppa-studio "%SRC%"
if errorlevel 1 goto failed

echo   Step 4/5: Build ^(OBS, Aitum, patches, plugins^) - your PC is busy now, about 20-30 minutes
powershell -NoProfile -ExecutionPolicy Bypass -File "%SRC%\build\build.ps1" -Work "%WORK%"
if errorlevel 1 goto failed

echo   Step 5/5: Copy the result and clean up the temporary files
for /f "usebackq delims=" %%V in (`powershell -NoProfile -Command "(Get-Content '%SRC%\floppa.json' -Raw | ConvertFrom-Json).version"`) do set "FSVER=%%V"
copy /y "%SRC%\dist\FloppaStudio-windows-x64.zip" "%OUTDIR%\FloppaStudio-%FSVER%-local.zip" >nul
copy /y "%SRC%\dist\FloppaStudio-windows-x64-update.zip" "%OUTDIR%\FloppaStudio-%FSVER%-local-update.zip" >nul
if exist "%WORK%" rmdir /s /q "%WORK%"
if exist "%SRC%" rmdir /s /q "%SRC%"
for /f %%S in ('powershell -NoProfile -Command "[int][double]::Parse((Get-Date -UFormat %%s))"') do set "END=%%S"
set /a "SECS=END-START", "MINS=SECS/60", "RSECS=SECS%%60"
echo.
echo   Done in %MINS% min %RSECS% s.
echo   %OUTDIR%\FloppaStudio-%FSVER%-local.zip
echo   %OUTDIR%\FloppaStudio-%FSVER%-local-update.zip
echo   Temporary build files are deleted; Build Tools, CMake and Git stay for the next build ^(option 2 removes them^).
echo.
pause
goto menu

rem --- 2. Remove everything ----------------------------------------------------------------------------------------
:remove
echo.
echo   This removes: %ROOT% ^(build files, CMake, Git, the Build Tools copy installed there^).
echo   The Visual Studio Installer program and the Visual C++ runtime stay ^(other programs and games use them^).
set "SURE="
set /p "SURE=  Type YES to remove: "
if /i not "%SURE%"=="YES" goto menu
if exist "%VS%" (
  echo   Uninstalling the Build Tools in %VS% ^(Windows asks for admin rights^)...
  powershell -NoProfile -Command ^
    "$s = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\setup.exe';" ^
    "if (Test-Path $s) { $p = Start-Process -FilePath $s -ArgumentList 'uninstall --installPath \"%VS%\" --passive --norestart' -Verb RunAs -Wait -PassThru; if ($p.ExitCode -notin 0, 3010) { exit 1 } }"
  if errorlevel 1 (
    echo   The Build Tools could not be uninstalled. Nothing else was removed.
    pause
    goto menu
  )
)
rmdir /s /q "%ROOT%" 2>nul
if exist "%ROOT%" powershell -NoProfile -Command "Start-Process cmd.exe -ArgumentList '/c rmdir /s /q \"%ROOT%\"' -Verb RunAs -Wait -WindowStyle Hidden"
if exist "%ROOT%" (
  echo   Some files in %ROOT% are still in use. Close other windows and choose 2 again.
) else (
  echo   Removed. Your PC is clean of this build setup again.
)
echo.
pause
goto menu

:failed
echo.
echo   Something went wrong ^(see the lines above^). Nothing was installed outside %ROOT%.
echo.
pause
goto menu
