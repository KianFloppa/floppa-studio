# Floppa Studio Windows build (runs on GitHub Actions, never on Kian's PC).
#
# 1. Gets OBS Studio and Aitum Stream Suite at the exact versions in floppa.json, from their official GitHub repos.
# 2. Applies our changes from patches/ and builds with the parts we don't need switched off.
# 3. Puts in the official, signed game capture hook files from the matching official OBS release
#    (anti-cheats only allow those; a self-built hook would be blocked or flagged). Their signatures are checked.
# 4. Packs FloppaStudio-windows-x64.zip.
#
# Usage (pwsh): ./build/build.ps1 [-Config Release] [-Work C:\fs]
# Release instead of OBS's usual RelWithDebInfo: full inlining (/Ob2), whole-program optimization (/GL + /LTCG) and
# /OPT:REF,ICF. Debug symbols are still written (separate pdbs zip).

param(
    [string] $Config = 'Release',
    [string] $Work = 'C:\fs'
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$Root = (Resolve-Path "$PSScriptRoot/..").Path
$Spec = Get-Content "$Root/floppa.json" -Raw | ConvertFrom-Json
$Version = $Spec.version
$ObsTag = $Spec.obs.tag
$AitumTag = $Spec.aitum.tag

# Local build (tools/floppa_studio_build.bat): portable MSVC from build/portable_msvc.ps1 and Ninja instead of an
# installed Visual Studio. The cloud keeps the Visual Studio generator and preset.
$Portable = $env:FLOPPA_PORTABLE_MSVC
if ($Portable) {
    & (Join-Path $PSScriptRoot 'portable_msvc.ps1') -Dest $Portable
    . (Join-Path $PSScriptRoot 'portable_msvc.ps1') -Dest $Portable -EnvOnly
    $PortableSdk = $env:WindowsSDKVersion.TrimEnd('\')
    if (-not (Get-Command cl.exe -ErrorAction SilentlyContinue)) { throw "cl.exe not found in $Portable (portable compiler incomplete)" }
}
function Step($Text) { Write-Host "::group::$Text"; Write-Host "== $Text" }
function EndStep { Write-Host '::endgroup::' }

Write-Host "Floppa Studio $Version from OBS Studio $ObsTag + Aitum Stream Suite $AitumTag"

# Short paths: OBS + CEF run into the Windows path length limit in deep folders.
if (Test-Path $Work) { Remove-Item $Work -Recurse -Force }
New-Item -ItemType Directory -Path $Work | Out-Null
$Obs = Join-Path $Work 'obs'
$Out = Join-Path $Work 'out'
$Dist = Join-Path $Root 'dist'
if (Test-Path $Dist) { Remove-Item $Dist -Recurse -Force }
New-Item -ItemType Directory -Path $Dist | Out-Null

# --- 1. Sources --------------------------------------------------------------------------------------------------
Step 'Get sources'
# Our patches use LF line endings: keep the sources exactly as they are in the repos.
git config --global core.autocrlf false
git config --global core.eol lf   # Aitum's .gitattributes (text=auto) would otherwise check out CRLF on Windows
git config --global advice.detachedHead false
git clone --depth 1 --branch $ObsTag --recurse-submodules --shallow-submodules $Spec.obs.repo $Obs
git clone --depth 1 --branch $AitumTag $Spec.aitum.repo (Join-Path $Obs 'plugins/aitum-stream-suite')
EndStep

Step 'Apply Floppa Studio changes'
foreach ($p in Get-ChildItem "$Root/patches/obs/*.patch" | Sort-Object Name) {
    Write-Host "OBS: $($p.Name)"
    git -C $Obs apply --verbose $p.FullName
}
foreach ($p in Get-ChildItem "$Root/patches/obs-websocket/*.patch" | Sort-Object Name) {
    Write-Host "obs-websocket: $($p.Name)"
    git -C (Join-Path $Obs 'plugins/obs-websocket') apply --verbose $p.FullName
}
foreach ($p in Get-ChildItem "$Root/patches/aitum/*.patch" | Sort-Object Name) {
    Write-Host "Aitum: $($p.Name)"
    git -C (Join-Path $Obs 'plugins/aitum-stream-suite') apply --verbose $p.FullName
}
EndStep

Step 'Floppa Studio name and icons'
# The OBS logo is the OBS Project's trademark: the app, window, tray and About icons become the Floppa Studio icon.
Copy-Item "$Root/assets/icon.ico" (Join-Path $Obs 'frontend/cmake/windows/obs-studio.ico') -Force
Copy-Item "$Root/assets/icon256.png" (Join-Path $Obs 'frontend/forms/images/obs.png') -Force
Copy-Item "$Root/assets/icon-paused256.png" (Join-Path $Obs 'frontend/forms/images/obs_paused.png') -Force
Copy-Item "$Root/assets/icon-active256.png" (Join-Path $Obs 'frontend/forms/images/tray_active.png') -Force
EndStep

# --- 2. Build ----------------------------------------------------------------------------------------------------
# Parts switched off: they can't work on this PC (no AJA/DeckLink cards, no NVIDIA or Intel encoder, CoreAudio is a
# Mac encoder) or aren't used (VLC source, VST, WebRTC/WHIP output, Lua/Python scripting, virtual camera,
# What's New). Service list and capture compatibility updates from the OBS servers are off: each Floppa Studio
# release brings the current lists.
$CmakeArgs = @(
    '--preset', 'windows-x64',
    '-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON',
    "-DOBS_VERSION_OVERRIDE=$ObsTag",
    "-DFLOPPA_STUDIO_VERSION=$Version",
    '-DENABLE_AJA=OFF',
    '-DENABLE_DECKLINK=OFF',
    '-DENABLE_NVENC=OFF',
    '-DENABLE_NVAFX=OFF',
    '-DENABLE_NVVFX=OFF',
    '-DENABLE_QSV11=OFF',
    '-DENABLE_COREAUDIO_ENCODER=OFF',
    '-DENABLE_VLC=OFF',
    '-DENABLE_VST=OFF',
    '-DENABLE_FREETYPE=OFF',
    '-DENABLE_WEBRTC=OFF',
    '-DENABLE_SCRIPTING=OFF',
    '-DENABLE_VIRTUALCAM=OFF',
    '-DENABLE_WHATSNEW=OFF',
    '-DENABLE_SERVICE_UPDATES=OFF',
    '-DENABLE_COMPAT_UPDATES=OFF'
)

Push-Location $Obs
try {
    Step 'Configure'
    if ($Portable) {
        # OBS's CMake reads two Visual Studio variables; with Ninja they are given by hand
        $CmakeArgs = @('-S', '.', '-B', 'build_x64', '-G', 'Ninja', "-DCMAKE_BUILD_TYPE=$Config",
            '-DCMAKE_C_COMPILER=cl', '-DCMAKE_CXX_COMPILER=cl', '-DCMAKE_VS_PLATFORM_NAME=x64',
            "-DCMAKE_VS_WINDOWS_TARGET_PLATFORM_VERSION=$PortableSdk", "-DCMAKE_SYSTEM_VERSION=$PortableSdk",
            '-DVIRTUALCAM_GUID=A3FCE0F5-3493-419F-958A-ABA1250EC20B', '-DENABLE_BROWSER=ON', '-DFLOPPA_NO_X86=ON') +
            $(if (Get-Command sccache -ErrorAction SilentlyContinue) {
                # compile cache (cloud): unchanged files come from the cache instead of being compiled again
                @('-DFLOPPA_EMBEDDED_PDB=ON', '-DCMAKE_C_COMPILER_LAUNCHER=sccache', '-DCMAKE_CXX_COMPILER_LAUNCHER=sccache')
            } else { @() }) +
            ($CmakeArgs | Where-Object { $_ -ne '--preset' -and $_ -ne 'windows-x64' })
    }
    cmake @CmakeArgs
    if ($LASTEXITCODE -ne 0) { throw 'Configure failed' }
    EndStep

    Step 'Build'
    if ($Portable) {
        cmake --build build_x64 --parallel
        if (Get-Command sccache -ErrorAction SilentlyContinue) { sccache --show-stats }
    }
    else { cmake --build --preset windows-x64 --config $Config --parallel -- /consoleLoggerParameters:Summary /noLogo }
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    EndStep

    Step 'Install'
    cmake --install build_x64 --prefix $Out --config $Config
    if ($LASTEXITCODE -ne 0) { throw 'Install failed' }
    EndStep
} finally {
    Pop-Location
}

# --- 3. Official signed game capture hook --------------------------------------------------------------------------
Step 'Official signed capture hook'
$OfficialZip = Join-Path $Work 'official.zip'
$Url = "https://github.com/obsproject/obs-studio/releases/download/$ObsTag/$($Spec.obs.officialZip)"
Invoke-WebRequest -Uri $Url -OutFile $OfficialZip
$Hash = (Get-FileHash $OfficialZip -Algorithm SHA256).Hash.ToLower()
if ($Hash -ne $Spec.obs.officialZipSha256) {
    throw "Official OBS zip has SHA-256 $Hash, floppa.json expects $($Spec.obs.officialZipSha256)"
}
$Official = Join-Path $Work 'official'
Expand-Archive -Path $OfficialZip -DestinationPath $Official
$HookSrc = Get-ChildItem -Path $Official -Recurse -Filter 'graphics-hook64.dll' | Select-Object -First 1
if (-not $HookSrc) { throw 'graphics-hook64.dll not found in the official zip' }
$HookSrcDir = $HookSrc.DirectoryName
$HookDst = Join-Path $Out 'core/win-capture/data'
if (-not (Test-Path $HookDst)) { throw "Our build has no $HookDst (layout changed?)" }

$HookFiles = @(
    'graphics-hook32.dll', 'graphics-hook64.dll',
    'inject-helper32.exe', 'inject-helper64.exe',
    'get-graphics-offsets32.exe', 'get-graphics-offsets64.exe',
    'obs-vulkan32.json', 'obs-vulkan64.json'
)
$Report = @("Game capture hook files: official, signed copies from $($Spec.obs.officialZip) (SHA-256 $Hash)", '')
foreach ($f in $HookFiles) {
    $src = Join-Path $HookSrcDir $f
    if (-not (Test-Path $src)) { throw "Official zip has no $f" }
    if ($f.EndsWith('.dll') -or $f.EndsWith('.exe')) {
        $sig = Get-AuthenticodeSignature $src
        $signer = if ($sig.SignerCertificate) { $sig.SignerCertificate.Subject } else { 'not signed' }
        # The hook DLLs are what gets loaded into games: they must carry a valid signature.
        if ($f.StartsWith('graphics-hook') -and $sig.Status -ne 'Valid') { throw "$f signature is $($sig.Status)" }
        $Report += "$f  signature: $($sig.Status), $signer"
    }
    Copy-Item $src (Join-Path $HookDst $f) -Force
    $Report += "$f  SHA-256 $((Get-FileHash $src -Algorithm SHA256).Hash.ToLower())"
}
$Report | ForEach-Object { Write-Host $_ }
EndStep

# --- 3b. Extra plugins (official release zips of GPL-2.0 plugins, pinned in floppa.json) ------------------------
# Spout2 output (Off World Live, signed by them). Floppa Input Overlay went in 0.9.3: floppa-native draws its sources.
Step 'Extra plugins'
New-Item -ItemType Directory -Path (Join-Path $Out 'plugins') -Force | Out-Null
foreach ($P in $Spec.plugins) {
    $PDir = Join-Path $Work "plugin-$($P.name)"
    New-Item -ItemType Directory -Path $PDir | Out-Null
    if (Get-Command gh -ErrorAction SilentlyContinue) {
        gh release download $P.tag --repo $P.repo --pattern $P.asset --dir $PDir
    } else {
        # local build (floppa_studio_build.bat): no gh login, read the public release through GitHub's API
        $Rel = Invoke-RestMethod -Uri "https://api.github.com/repos/$($P.repo)/releases/tags/$($P.tag)" -Headers @{ 'User-Agent' = 'floppa-studio-build' }
        $Asset = $Rel.assets | Where-Object { $_.name -like $P.asset } | Select-Object -First 1
        if (-not $Asset) { throw "No $($P.asset) in $($P.repo) release $($P.tag)" }
        Invoke-WebRequest -Uri $Asset.browser_download_url -OutFile (Join-Path $PDir $Asset.name)
    }
    $PZip = Get-ChildItem -Path $PDir -Filter '*.zip' | Select-Object -First 1
    if (-not $PZip) { throw "No $($P.asset) in $($P.repo) release $($P.tag)" }
    $PHash = (Get-FileHash $PZip.FullName -Algorithm SHA256).Hash.ToLower()
    if ($P.sha256 -and $PHash -ne $P.sha256) { throw "$($PZip.Name) has SHA-256 $PHash, floppa.json expects $($P.sha256)" }
    Write-Host "$($P.title): $($PZip.Name) SHA-256 $PHash"
    $PX = Join-Path $PDir 'x'
    Expand-Archive -Path $PZip.FullName -DestinationPath $PX
    $PDll = Get-ChildItem -Path $PX -Recurse -Filter "$($P.name).dll" | Select-Object -First 1
    if (-not $PDll) { throw "$($P.name).dll not found in $($PZip.Name)" }
    if ($PDll.Directory.Name -eq '64bit') {
        # legacy layout: <name>/bin/64bit/<name>.dll + <name>/data -> portable legacy folders
        $PRoot = $PDll.Directory.Parent.Parent.FullName
        New-Item -ItemType Directory -Path (Join-Path $Out 'obs-plugins/64bit') -Force | Out-Null
        Copy-Item "$($PDll.Directory.FullName)\*" (Join-Path $Out 'obs-plugins/64bit') -Recurse -Force
        Copy-Item (Join-Path $PRoot 'data') (Join-Path $Out "data/obs-plugins/$($P.name)") -Recurse -Force
    } else {
        # OBS 33 layout: <name>/<name>.dll + <name>/data -> <root>/plugins/<name>
        Copy-Item $PDll.Directory.FullName (Join-Path $Out "plugins/$($P.name)") -Recurse -Force
    }
    $Report += ''
    $Report += "$($P.title) $($P.tag) from https://github.com/$($P.repo) ($($PZip.Name), SHA-256 $PHash)"
}
EndStep

# --- 4. Package --------------------------------------------------------------------------------------------------
Step 'Package'
# Debug symbols go in a separate zip (kept as a build artifact for crash reports, not in the download).
$Pdbs = Join-Path $Work 'pdbs'
New-Item -ItemType Directory -Path $Pdbs | Out-Null
Get-ChildItem -Path $Out -Recurse -Filter '*.pdb' | ForEach-Object {
    $rel = $_.FullName.Substring($Out.Length + 1)
    $dst = Join-Path $Pdbs $rel
    New-Item -ItemType Directory -Path (Split-Path $dst) -Force | Out-Null
    Move-Item $_.FullName $dst
}

# FFmpeg (avformat, prebuilt by the OBS Project) still loads srt.dll and librist.dll when it starts, even though
# Floppa Studio has no SRT/RIST output any more. They used to be installed because the removed output linked them,
# so copy them from OBS's prebuilt libraries; without them FFmpeg, and with it Floppa Studio, would not start.
foreach ($Lib in @('srt.dll', 'librist.dll')) {
    $Dst = Join-Path $Out "bin/64bit/$Lib"
    if (-not (Test-Path $Dst)) {
        $Src = Get-ChildItem (Join-Path $Obs '.deps') -Recurse -File -Filter $Lib -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match 'x64|64' } | Select-Object -First 1
        if (-not $Src) { $Src = Get-ChildItem (Join-Path $Obs '.deps') -Recurse -File -Filter $Lib -ErrorAction SilentlyContinue | Select-Object -First 1 }
        if (-not $Src) { throw "$Lib not found in OBS's prebuilt libraries; FFmpeg needs it" }
        Copy-Item $Src.FullName $Dst
        Write-Host "copied $Lib for FFmpeg from $($Src.FullName)"
    }
}

# Launcher in the main folder: FloppaStudio.exe there starts bin\64bit\FloppaStudio.exe (OBS needs its own folder
# as the working folder), so nobody has to dig for the exe (Kian, 2026-12-14).
$LauncherBuild = Join-Path $Work 'launcher'
$LauncherArgs = if ($Portable) { @('-G', 'Ninja', '-DCMAKE_BUILD_TYPE=Release', '-DCMAKE_C_COMPILER=cl') } else { @('-A', 'x64') }
cmake -S (Join-Path $Root 'launcher') -B $LauncherBuild @LauncherArgs "-DFS_VERSION=$Version"
if ($LASTEXITCODE -ne 0) { throw 'launcher configure failed' }
cmake --build $LauncherBuild --config Release
if ($LASTEXITCODE -ne 0) { throw 'launcher build failed' }
$LauncherExe = if ($Portable) { Join-Path $LauncherBuild 'FloppaStudio.exe' } else { Join-Path $LauncherBuild 'Release/FloppaStudio.exe' }
Copy-Item $LauncherExe (Join-Path $Out 'FloppaStudio.exe')

# Import tool (import/, Rust): Tools > Import from OBS Studio (with Aitum Stream Suite) starts it
Step 'Import tool (Rust)'
if ($Portable) { $env:VCINSTALLDIR = "$Portable\VC\" }   # cargo finds the portable linker and libraries through it
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    if (-not $env:GITHUB_ACTIONS) { Write-Host 'Rust (cargo) not installed: no import tool in this local build.' }
    else { throw 'cargo (Rust) not found on the runner' }
} else {
# The cloud build keeps the Rust build folder between builds (FLOPPA_IMPORT_TARGET, cached by the workflow outside
# $Work, which is emptied at the start): unchanged, the tool is ready in seconds instead of ~26 s.
$ImportTarget = if ($env:FLOPPA_IMPORT_TARGET) { $env:FLOPPA_IMPORT_TARGET } else { Join-Path $Work 'import-target' }
$ImportExe = Join-Path $ImportTarget 'release/floppa-import.exe'
if ($env:FLOPPA_IMPORT_CACHED -eq 'true' -and (Test-Path $ImportExe)) {
    Write-Host 'Import tool unchanged: using the cached build.'
} else {
    cargo build --release --locked --manifest-path (Join-Path $Root 'import/Cargo.toml') --target-dir $ImportTarget
    if ($LASTEXITCODE -ne 0) { throw 'Import tool build failed' }
}
Copy-Item (Join-Path $ImportTarget 'release/floppa-import.exe') (Join-Path $Out 'bin/64bit/floppa-import.exe') -Force
}
EndStep

# Floppa Native (native/floppa-native, Rust): Floppa Studio's own sources that replace browser sources, first the
# FINALS DATA pop-ups (docs/NATIVE.md). It looks up libobs's functions at runtime in the already loaded obs.dll, so it
# needs nothing from the OBS build. Its build folder sits next to the import tool's (same cache).
Step 'Floppa Native (Rust)'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    if (-not $env:GITHUB_ACTIONS) { Write-Host 'Rust (cargo) not installed: no Floppa Native in this local build.' }
    else { throw 'cargo (Rust) not found on the runner' }
} else {
$NativeTarget = if ($env:FLOPPA_IMPORT_TARGET) { Join-Path $env:FLOPPA_IMPORT_TARGET 'native' } else { Join-Path $Work 'native-target' }
cargo build --release --locked --lib --manifest-path (Join-Path $Root 'native/floppa-native/Cargo.toml') --target-dir $NativeTarget
if ($LASTEXITCODE -ne 0) { throw 'Floppa Native build failed' }
$NativeDir = Join-Path $Out 'obs-plugins/64bit'
New-Item -ItemType Directory -Path $NativeDir -Force | Out-Null
Copy-Item (Join-Path $NativeTarget 'release/floppa_native.dll') (Join-Path $NativeDir 'floppa-native.dll') -Force
# built-in alert sounds (Android notification sounds, Apache 2.0, and Kenney jingles, CC0: sounds/CREDITS.md) as files
# next to the DLL, with their license, not inside it
$Sounds = Join-Path $NativeDir 'floppa-native-sounds'
New-Item -ItemType Directory -Path $Sounds -Force | Out-Null
Copy-Item (Join-Path $Root 'native/floppa-native/sounds/*') $Sounds -Force
}
EndStep

# Portable: settings stay in this folder (the build already defaults to it; the file makes it obvious).
Set-Content -Path (Join-Path $Out 'portable_mode.txt') -Value 'Floppa Studio keeps its settings in the config folder next to it.'
Copy-Item "$Root/LICENSE" (Join-Path $Out 'LICENSE.txt')
@(
    "Floppa Studio $Version",
    '',
    "Built from OBS Studio $ObsTag ($($Spec.obs.repo)) and Aitum Stream Suite $AitumTag ($($Spec.aitum.repo)),",
    'both GPL-2.0. Floppa Studio is not made by or connected with the OBS Project or Aitum.',
    '',
    'Source code of this exact build, with every change: https://github.com/KianFloppa/floppa-studio',
    "  (floppa.json pins the versions, patches/ holds the changes, build/build.ps1 is the build).",
    '',
    'Start: FloppaStudio.exe in this folder (or use floppa_studio.bat from the website to install and update)',
    'Website: https://floppastudio.pages.dev',
    '',
    $Report
) | Set-Content -Path (Join-Path $Out 'README.txt')

# Smaller download (Kian, 2026-12-14): English and German only for the browser engine and every text file
# (the app is English; CEF needs en-US.pak), only the Gaming template of Aitum, and no pdb leftovers.
$CefLoc = Join-Path $Out 'core/obs-browser/locales'
if (Test-Path $CefLoc) { Get-ChildItem $CefLoc -Filter *.pak | Where-Object { $_.BaseName -notin @('en-US', 'de') } | Remove-Item -Force }
Get-ChildItem $Out -Recurse -Directory -Filter locale | ForEach-Object {
    Get-ChildItem $_.FullName -File -Filter *.ini | Where-Object { $_.BaseName -notin @('en-US', 'de-DE') } | Remove-Item -Force
}
$Tpl = Join-Path $Out 'core/aitum-stream-suite/data/scenecollections'
if (Test-Path $Tpl) { Get-ChildItem $Tpl | Where-Object { $_.Name -notlike 'Gaming*' } | Remove-Item -Recurse -Force }
Get-ChildItem $Out -Recurse -File -Filter *.pdb | Remove-Item -Force
# Luma Wipe is not built (patches/obs/0012); its wipe pictures and effect go too (Kian, 2026-12-16)
$Luma = Join-Path $Out 'core/obs-transitions/data'
foreach ($n in @('luma_wipes', 'luma_wipe_transition.effect')) {
    $p = Join-Path $Luma $n
    if (Test-Path $p) { Remove-Item $p -Recurse -Force }
}
# Update window (updater/floppa-update.ps1): the app copies it to %TEMP% and runs it for UPDATE NOW
Copy-Item (Join-Path $Root 'updater/floppa-update.ps1') (Join-Path $Out 'data/obs-studio/floppa-update.ps1') -Force
# The browser engine's own en-GB.pak stays: the browser folder is the small-update fingerprint, so any change
# there makes the next update a full download. 0.4.3 cleanups (Kian, 2026-12-15): one English ("English", the US texts; British English was a near copy),
# no second-PC input tool (Floppa Studio is a one-PC setup), no Mac/old-format image readers and the unused
# minimal window driver (only the app's own menus use Qt's readers), no LUT example files (the LUT filter stays)
$LocIni = Join-Path $Out 'data/obs-studio/locale.ini'
if (Test-Path $LocIni) {
    $Ini = Get-Content $LocIni -Raw
    $Ini = [regex]::Replace($Ini, '(?ms)^\[en-GB\].*?(?=^\[|\z)', '')
    $Ini = [regex]::Replace($Ini, '(?m)^(\[en-US\]\s*\r?\nName=).*$', '${1}English')
    Set-Content $LocIni $Ini -NoNewline
}
# 0.9.3: scripts without a script engine, and FFmpeg's device and filter libraries: only avdevice_register_all used them
# (patches/obs/0039). The app deletes them from older installs itself (FloppaRemoveOldFiles), names there and here alike
foreach ($Gone in @('core/frontend-tools/data/scripts', 'bin/64bit/avdevice-62.dll', 'bin/64bit/avfilter-11.dll', 'bin/64bit/Qt6Xml.dll', 'core/obs-filters/data/LUTs',
        'bin/64bit/imageformats/qicns.dll', 'bin/64bit/imageformats/qtga.dll', 'bin/64bit/imageformats/qwbmp.dll',
        'bin/64bit/imageformats/qtiff.dll', 'bin/64bit/platforms/qminimal.dll')) {
    $P = Join-Path $Out $Gone
    if (Test-Path $P) { Remove-Item $P -Recurse -Force } else { Write-Host "Cleanup: $Gone not found (already gone?)" }
}

# Base: the browser engine (core/obs-browser) is most of the size and only changes with a new OBS version. Its
# fingerprint goes into base.txt; the update zip leaves it out, so an update with the same base is small.
$BaseFiles = Get-ChildItem (Join-Path $Out 'core/obs-browser') -Recurse -File | Sort-Object FullName
$BaseText = ($BaseFiles | ForEach-Object { "$($_.FullName.Substring($Out.Length)) $((Get-FileHash $_.FullName -Algorithm SHA256).Hash)" }) -join "`n"
$Base = [System.BitConverter]::ToString([System.Security.Cryptography.SHA256]::Create().ComputeHash([System.Text.Encoding]::UTF8.GetBytes($BaseText))).Replace('-', '').Substring(0, 16).ToLower()
Set-Content -Path (Join-Path $Out 'base.txt') -Value $Base -NoNewline

# What is in the build (for the log and the release notes)
Write-Host 'Modules:'
Get-ChildItem -Path (Join-Path $Out 'core') -Directory | ForEach-Object { Write-Host "  $($_.Name)" }

# 7-Zip in the cloud; on a PC without it (local build) .NET's zip writer, same files
function New-Zip([string] $Dir, [string] $ZipPath, [string] $Skip = '') {
    if (Get-Command 7z -ErrorAction SilentlyContinue) {
        if ($Skip) { 7z a -tzip -mx=5 -mmt=on $ZipPath "$Dir\*" "-xr!$Skip" | Out-Null } else { 7z a -tzip -mx=5 -mmt=on $ZipPath "$Dir\*" | Out-Null }
        return
    }
    Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $Z = [System.IO.Compression.ZipFile]::Open($ZipPath, 'Create')
    try {
        Get-ChildItem $Dir -Recurse -File | ForEach-Object {
            $Rel = $_.FullName.Substring($Dir.Length).TrimStart('\').Replace('\', '/')
            if ($Skip -and ($Rel -split '/') -contains $Skip) { return }
            [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($Z, $_.FullName, $Rel, 'Optimal')
        }
    } finally { $Z.Dispose() }
}
$Zip = Join-Path $Dist 'FloppaStudio-windows-x64.zip'
New-Zip $Out $Zip
$UpZip = Join-Path $Dist 'FloppaStudio-windows-x64-update.zip'
New-Zip $Out $UpZip 'obs-browser'
$UpHash = (Get-FileHash $UpZip -Algorithm SHA256).Hash.ToLower()
$UpSize = [math]::Round((Get-Item $UpZip).Length / 1MB, 1)
New-Zip $Pdbs (Join-Path $Dist 'FloppaStudio-windows-x64-pdbs.zip')
# Installer (the main download): Inno Setup, installed with Chocolatey on the runner when missing
$Iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
if (-not (Test-Path $Iscc) -and (Get-Command choco -ErrorAction SilentlyContinue)) {
    choco install innosetup -y --no-progress | Out-Null
}
if (Test-Path $Iscc) {
    $NumVersion = ($Version -replace '-beta\.(\d+)$', '.$1')   # 0.6.0-beta.2 -> 0.6.0.2 (Windows file version)
    & $Iscc /Q "/DAppVersion=$Version" "/DAppNumVersion=$NumVersion" "/DSourceDir=$Out" "/DOutDir=$Dist" (Join-Path $Root 'installer/floppastudio.iss')
    if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
    $SetupExe = Join-Path $Dist 'FloppaStudio-Setup.exe'
    $SetupHash = (Get-FileHash $SetupExe -Algorithm SHA256).Hash.ToLower()
    $SetupSize = [math]::Round((Get-Item $SetupExe).Length / 1MB, 1)
} elseif ($Portable) {
    # local build: the zips are enough to try it out; the installer comes from the cloud build
    Write-Host 'Inno Setup not installed: no installer in this local build (the zips are made).'
    $SetupHash = ''; $SetupSize = 0
} else {
    throw 'Inno Setup (ISCC.exe) not found'
}
$ZipHash = (Get-FileHash $Zip -Algorithm SHA256).Hash.ToLower()
$Size = [math]::Round((Get-Item $Zip).Length / 1MB, 1)
Set-Content -Path (Join-Path $Dist 'FloppaStudio-windows-x64.zip.sha256') -Value "$ZipHash  FloppaStudio-windows-x64.zip"
Set-Content -Path (Join-Path $Dist 'build-info.json') -Value (@{
    version = $Version; obs = $ObsTag; aitum = $AitumTag; plugins = @($Spec.plugins | ForEach-Object { "$($_.name) $($_.tag)" }); sha256 = $ZipHash; sizeMB = $Size; base = $Base; updateSha256 = $UpHash; updateSizeMB = $UpSize; setupSha256 = $SetupHash; setupSizeMB = $SetupSize
    modules = @(Get-ChildItem -Path (Join-Path $Out 'core') -Directory | ForEach-Object { $_.Name })
} | ConvertTo-Json)
Write-Host "FloppaStudio-windows-x64.zip: $Size MB, SHA-256 $ZipHash; update zip $UpSize MB (base $Base)"
EndStep
