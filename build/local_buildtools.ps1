# Installs the Visual Studio 2026 Build Tools for a local build (tools/floppa_studio_build.bat) into their own folder.
# Every failure says what happened and where the installer log is.
param([Parameter(Mandatory)] [string] $Vs, [Parameter(Mandatory)] [string] $Root)
$ErrorActionPreference = 'Stop'
$VsWhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'

# Our instance as the Visual Studio Installer knows it (null when it doesn't know the folder)
function Get-Instance {
    if (-not (Test-Path $VsWhere)) { return $null }
    $All = & $VsWhere -all -prerelease -products * -format json | Out-String | ConvertFrom-Json
    return $All | Where-Object { $_.installationPath -and ((Resolve-Path $_.installationPath -ErrorAction SilentlyContinue).Path -eq (Resolve-Path $Vs -ErrorAction SilentlyContinue).Path) } | Select-Object -First 1
}
function Test-Ready {
    $I = Get-Instance
    $Atl = Get-ChildItem "$Vs\VC\Tools\MSVC\14.44*\atlmfc\include\atlbase.h" -ErrorAction SilentlyContinue
    $Vc = (Test-Path "$Vs\VC\Auxiliary\Build\vcvarsall.bat") -and (Test-Path "$Vs\VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt")
    return [bool]$I -and ($I.isComplete -ne $false) -and [bool]$Atl -and $Vc
}
function Fail($Text) {
    Write-Host ''
    Write-Host "  $Text"
    Write-Host "  Installer logs: $env:TEMP (files named dd_*.log, newest first)"
    exit 1
}

if (Test-Ready) { Write-Host '  Step 3/5: Build Tools already installed'; exit 0 }

Write-Host '  Step 3/5: Visual Studio 2026 Build Tools (first time only, about 4 GB download)'
Write-Host '  The installer first shows "Getting the Visual Studio Installer ready". That can take a few minutes:'
Write-Host '  do not close it, it closes by itself when everything is installed.'

$Busy = Get-Process -Name 'vs_installer', 'setup', 'vs_bootstrapper', 'vs_buildtools' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -like '*Microsoft Visual Studio\Installer*' -or $_.Name -like 'vs_*' }
if ($Busy) { Fail 'The Visual Studio Installer is still running from before. Close it (or restart the PC) and choose 1 again.' }

$Setup = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\setup.exe'
# Known to the installer but files are missing (an earlier cleanup deleted some): repair it in place
if ((Get-Instance) -and (Test-Path $Setup)) {
    Write-Host '  Repairing the Build Tools (files are missing; admin prompt, a few minutes)...'
    try { $R = Start-Process -FilePath $Setup -ArgumentList "repair --installPath `"$Vs`" --passive --norestart" -Verb RunAs -Wait -PassThru }
    catch { Fail 'The admin prompt was declined, so the Build Tools were not repaired.' }
    if (Test-Ready) { Write-Host '  Build Tools repaired.'; exit 0 }
    Write-Host "  The repair did not fix it (code $($R.ExitCode)), installing fresh instead..."
}
if (Test-Path $Vs) {
    Write-Host '  Removing the half-finished install first (admin prompt)...'
    $Cmd = "/c (if exist `"$Setup`" `"$Setup`" uninstall --installPath `"$Vs`" --passive --norestart) & rmdir /s /q `"$Vs`""
    try { Start-Process cmd.exe -ArgumentList $Cmd -Verb RunAs -Wait -WindowStyle Hidden }
    catch { Fail 'The admin prompt was declined, so the old install could not be removed.' }
    if (Test-Path $Vs) { Fail "Could not delete $Vs. Restart the PC and choose 1 again." }
}

$Exe = Join-Path $Root 'vs_buildtools.exe'
try { Invoke-WebRequest -UseBasicParsing 'https://aka.ms/vs/18/stable/vs_buildtools.exe' -OutFile $Exe }
catch { Fail "Could not download the Build Tools installer: $($_.Exception.Message)" }

$InstallArgs = @(
    '--installPath', "`"$Vs`"",
    '--add', 'Microsoft.VisualStudio.Workload.VCTools',
    '--add', 'Microsoft.VisualStudio.Component.VC.14.44.17.14.x86.x64',
    '--add', 'Microsoft.VisualStudio.Component.VC.14.44.17.14.ATL',
    '--add', 'Microsoft.VisualStudio.Component.Windows11SDK.26100',
    '--passive', '--wait', '--norestart', '--nocache'
) -join ' '
try { $P = Start-Process -FilePath $Exe -ArgumentList $InstallArgs -Verb RunAs -Wait -PassThru }
catch { Fail 'The admin prompt was declined, so the Build Tools were not installed.' }
switch ($P.ExitCode) {
    0 {}
    3010 { Write-Host '  Installed (Windows wants a restart later, the build works without it).' }
    1602 { Fail 'The installer was cancelled.' }
    5007 { Fail 'The installer was blocked by another running install. Restart the PC and choose 1 again.' }
    default { Fail "The installer stopped with code $($P.ExitCode)." }
}
if (-not (Test-Path "$Vs\VC")) { Fail 'Windows needs a restart before the Build Tools can be installed (an earlier repair is waiting for it). Restart the PC, then choose 1 again.' }
if (-not (Test-Ready)) { Fail 'The installer finished but the Build Tools are not complete.' }
Write-Host '  Build Tools installed.'
