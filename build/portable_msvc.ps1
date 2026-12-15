# Portable MSVC for local builds (tools/floppa_studio_build.bat): the C++ compiler, ATL and the Windows SDK, downloaded
# straight from Microsoft's Visual Studio servers and unpacked into one folder. No Visual Studio Installer, no admin
# rights, no registry entries, no restart. Removing it = deleting the folder.
# Same idea as github.com/mmozeiko portable-msvc (public domain), written again in PowerShell.
#
#   portable_msvc.ps1 -Dest C:\FloppaStudioBuild\msvc            downloads (once) and prints nothing else
#   . portable_msvc.ps1 -Dest ... -EnvOnly                         sets PATH/INCLUDE/LIB for this PowerShell session
param(
    [Parameter(Mandatory)] [string] $Dest,
    [string] $Msvc = '14.44.17.14',        # same toolset as the cloud build (floppa.json pins OBS 33.0.3)
    [string] $Sdk = '26100',               # Windows SDK 10.0.26100
    [switch] $EnvOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Set-MsvcEnv {
    $Tools = Get-ChildItem "$Dest\VC\Tools\MSVC" -Directory | Sort-Object Name | Select-Object -Last 1
    $SdkInc = Get-ChildItem "$Dest\Windows Kits\10\Include" -Directory | Sort-Object Name | Select-Object -Last 1
    if (-not $Tools -or -not $SdkInc) { throw "Portable MSVC in $Dest is incomplete" }
    $SdkVer = $SdkInc.Name
    $Kits = "$Dest\Windows Kits\10"
    $env:VCToolsInstallDir = "$($Tools.FullName)\"
    $env:WindowsSdkDir = "$Kits\"
    $env:WindowsSDKVersion = "$SdkVer\"
    $env:INCLUDE = @("$($Tools.FullName)\include", "$($Tools.FullName)\atlmfc\include",
        "$Kits\Include\$SdkVer\ucrt", "$Kits\Include\$SdkVer\shared", "$Kits\Include\$SdkVer\um",
        "$Kits\Include\$SdkVer\winrt", "$Kits\Include\$SdkVer\cppwinrt") -join ';'
    $env:LIB = @("$($Tools.FullName)\lib\x64", "$($Tools.FullName)\atlmfc\lib\x64",
        "$Kits\Lib\$SdkVer\ucrt\x64", "$Kits\Lib\$SdkVer\um\x64") -join ';'
    $env:PATH = "$($Tools.FullName)\bin\Hostx64\x64;$Kits\bin\$SdkVer\x64;$env:PATH"
    return $SdkVer
}

if ($EnvOnly) { $null = Set-MsvcEnv; return }
# Two parts, each with its own marker, so a fix to one part never re-downloads (or deletes) the other.
# The compiler part is kept: a compiler helper (mspdbsrv, VCTIP) left over from a stopped build can still hold its
# files. ".sdk" says which SDK recipe made the Windows Kits folder (2: all header packages, d3d9.h was missing).
foreach ($Name in 'mspdbsrv', 'vctip', 'cl', 'link') {
    Get-Process -Name $Name -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($Dest, 'OrdinalIgnoreCase') } |
        Stop-Process -Force -ErrorAction SilentlyContinue
}
# the marker alone isn't enough: an earlier cleanup that got stopped halfway deleted cl.exe but left the marker
$VcFiles = (Test-Path "$Dest\VC\Tools\MSVC\*\bin\Hostx64\x64\cl.exe") -and (Test-Path "$Dest\VC\Tools\MSVC\*\bin\Hostx64\x64\link.exe") -and
    (Test-Path "$Dest\VC\Tools\MSVC\*\atlmfc\include\atlbase.h") -and (Test-Path "$Dest\VC\Tools\MSVC\*\include\vector")
$VcDone = ((Test-Path "$Dest\.vc") -or (Test-Path "$Dest\.complete")) -and $VcFiles
$SdkDone = (Test-Path "$Dest\.sdk") -and ((Get-Content "$Dest\.sdk" -Raw) -match 'recipe 2')
if ($VcDone -and $SdkDone) { return }
New-Item -ItemType Directory -Path $Dest -Force | Out-Null
$Dl = Join-Path $Dest '_downloads'
New-Item -ItemType Directory -Path $Dl -Force | Out-Null

# 1. Visual Studio's own package list (the same one the installer reads)
$Channel = Invoke-RestMethod 'https://aka.ms/vs/17/release/channel'
$ManUrl = ($Channel.channelItems | Where-Object { $_.id -eq 'Microsoft.VisualStudio.Manifests.VisualStudio' }).payloads[0].url
$Packages = (Invoke-RestMethod $ManUrl).packages
function Get-Pkg($Id) {
    $P = $Packages | Where-Object { $_.id -ieq $Id -and (-not $_.language -or $_.language -eq 'en-US') } | Select-Object -First 1
    if (-not $P) { throw "Package $Id is not in Microsoft's package list (MSVC $Msvc no longer offered?)" }
    return $P
}
function Get-Payload($Payload) {
    # downloads go to a .part file first, so a stopped run never leaves a half file under the real name;
    # a cached file that doesn't match its SHA-256 is downloaded again once
    $Out = Join-Path $Dl ([IO.Path]::GetFileName($Payload.fileName))
    $Want = if ($Payload.sha256) { $Payload.sha256.ToUpper() } else { '' }
    for ($Try = 1; $Try -le 2; $Try++) {
        if (-not (Test-Path $Out)) {
            Invoke-WebRequest -UseBasicParsing $Payload.url -OutFile "$Out.part"
            Move-Item "$Out.part" $Out -Force
        }
        if (-not $Want -or (Get-FileHash $Out -Algorithm SHA256).Hash -eq $Want) { return $Out }
        Remove-Item $Out -Force
    }
    throw "$($Payload.fileName) is damaged twice in a row (SHA-256 does not match); check the internet connection"
}

# 2. MSVC compiler, C/C++ runtime and ATL (.vsix files are zips; their Contents\ goes into $Dest)
Add-Type -AssemblyName System.IO.Compression.FileSystem
$VcIds = @(
    "Microsoft.VC.$Msvc.Tools.HostX64.TargetX64.base",
    "Microsoft.VC.$Msvc.Tools.HostX64.TargetX64.Res.base",
    "Microsoft.VC.$Msvc.CRT.Headers.base",
    "Microsoft.VC.$Msvc.CRT.x64.Desktop.base",
    "Microsoft.VC.$Msvc.CRT.x64.Store.base",
    "Microsoft.VC.$Msvc.ATL.Headers.base",
    "Microsoft.VC.$Msvc.ATL.X64.base"
)
if (-not $VcDone) {
foreach ($Id in $VcIds) {
    Write-Host "    $Id"
    foreach ($Pl in (Get-Pkg $Id).payloads) {
        $File = Get-Payload $Pl
        $Zip = [IO.Compression.ZipFile]::OpenRead($File)
        try {
            foreach ($E in $Zip.Entries) {
                if (-not $E.FullName.StartsWith('Contents/') -or $E.FullName.EndsWith('/')) { continue }
                $Target = Join-Path $Dest ([Uri]::UnescapeDataString($E.FullName.Substring(9)))
                New-Item -ItemType Directory -Path (Split-Path $Target) -Force | Out-Null
                [IO.Compression.ZipFileExtensions]::ExtractToFile($E, $Target, $true)
            }
        } finally { $Zip.Dispose() }
    }
}
Set-Content -Path "$Dest\.vc" -Value "MSVC $Msvc"
}

if (-not $SdkDone) {
if (Test-Path "$Dest\Windows Kits") { Remove-Item "$Dest\Windows Kits" -Recurse -Force }
Remove-Item "$Dest\_sdk" -Recurse -Force -ErrorAction SilentlyContinue
# 3. Windows SDK: only the MSIs a desktop x64 build needs, plus the .cab files each MSI names, then unpacked with
#    msiexec /a (an "administrative image": just extracts files, no install, no admin rights)
$SdkPkg = Get-Pkg "Win11SDK_10.0.$Sdk"
# every header MSI (d3d9.h, for one, sits in a different one than its neighbours), the x64 and shared libraries, and
# the desktop tools (rc.exe, mt.exe); nothing for ARM
function Test-SdkMsi($Name) {
    if (-not $Name.EndsWith('.msi') -or $Name -match 'arm') { return $false }
    return $Name -match 'Headers|Desktop Libs x64|Store Apps Libs|Desktop Tools x64|Store Apps Tools|Universal CRT'
}
$Cabs = @{}
foreach ($Pl in $SdkPkg.payloads) {
    $Name = [IO.Path]::GetFileName($Pl.fileName)
    if ($Name.EndsWith('.cab')) { $Cabs[$Name] = $Pl }
}
$Got = @()
foreach ($Pl in $SdkPkg.payloads) {
    $Name = [IO.Path]::GetFileName($Pl.fileName)
    if (-not (Test-SdkMsi $Name)) { continue }
    Write-Host "    $Name"
    $File = Get-Payload $Pl
    $Got += $File
    $Text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($File))
    foreach ($M in [regex]::Matches($Text, '[0-9a-f]{32}\.cab')) {
        if ($Cabs.ContainsKey($M.Value)) { $null = Get-Payload $Cabs[$M.Value] }
    }
}
if ($Got.Count -lt 5) { throw "Windows SDK 10.0.${Sdk}: only $($Got.Count) of its parts found in Microsoft's package list" }
$SdkTmp = Join-Path $Dest '_sdk'
foreach ($File in $Got) {
    $P = Start-Process msiexec.exe -ArgumentList @('/a', "`"$File`"", '/quiet', '/qn', "TARGETDIR=`"$SdkTmp`"") -Wait -PassThru -NoNewWindow
    if ($P.ExitCode -ne 0) { throw "Unpacking $([IO.Path]::GetFileName($File)) failed (msiexec $($P.ExitCode))" }
}
Move-Item "$SdkTmp\Windows Kits" "$Dest\Windows Kits"
Remove-Item $SdkTmp -Recurse -Force
Get-ChildItem $Dest -Filter '*.msi' -Recurse | Remove-Item -Force
}
Remove-Item $Dl -Recurse -Force -ErrorAction SilentlyContinue

$SdkVer = Set-MsvcEnv
foreach ($H in @('shared\d3d9.h', 'um\d3d11.h', 'um\windows.h', 'ucrt\stdio.h', 'shared\dxgi.h')) {
    if (-not (Test-Path "$Dest\Windows Kits\10\Include\$SdkVer\$H")) { throw "Windows SDK unpacked without $H" }
}
Set-Content -Path "$Dest\.sdk" -Value "recipe 2: Windows SDK $SdkVer"
Write-Host "    MSVC $Msvc and Windows SDK $SdkVer ready"
