# Floppa Studio updater window. Floppa Studio copies this file to %TEMP% and starts it when you press UPDATE NOW
# (frontend/widgets/OBSBasic_Updater.cpp in patches/obs). It shows a window with a progress bar for every step:
# waiting for Floppa Studio to close, downloading (MB and speed), checking the SHA-256, unpacking and installing.
# Then it starts the new version. Nothing is sent anywhere; the download comes from this project's GitHub releases.
param(
    [Parameter(Mandatory)] [string] $Root,
    [Parameter(Mandatory)] [string] $Version,
    [string] $Sha = '',
    [int] $ProcId = 0,
    [string] $Base = '',
    [string] $UpSha = ''
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, System.IO.Compression, System.IO.Compression.FileSystem
[System.Windows.Forms.Application]::EnableVisualStyles()
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Lock = Join-Path $Root 'update.lock'   # the launcher sees it and doesn't start a second Floppa Studio meanwhile
Set-Content -Path $Lock -Value $PID -ErrorAction SilentlyContinue

# ---- window --------------------------------------------------------------------------------------------------
$Bg = [Drawing.Color]::FromArgb(22, 24, 28); $Track = [Drawing.Color]::FromArgb(44, 48, 56)
$Green = [Drawing.Color]::FromArgb(0, 210, 153); $Shine = [Drawing.Color]::FromArgb(120, 255, 214)
$Muted = [Drawing.Color]::FromArgb(163, 171, 180); $Red = [Drawing.Color]::FromArgb(255, 99, 99)

$Form = New-Object Windows.Forms.Form
$Form.Text = 'Floppa Studio update'
$Form.FormBorderStyle = 'FixedSingle'; $Form.MaximizeBox = $false; $Form.MinimizeBox = $true
$Form.StartPosition = 'CenterScreen'; $Form.ClientSize = New-Object Drawing.Size(540, 190)
$Form.BackColor = $Bg; $Form.ForeColor = [Drawing.Color]::White; $Form.TopMost = $true
$ExeIcon = Join-Path $Root 'bin\64bit\FloppaStudio.exe'
if (Test-Path $ExeIcon) { try { $Form.Icon = [Drawing.Icon]::ExtractAssociatedIcon($ExeIcon) } catch {} }

$Title = New-Object Windows.Forms.Label
$Title.Text = "Updating Floppa Studio to $Version"
$Title.Font = New-Object Drawing.Font('Segoe UI', 14, [Drawing.FontStyle]::Bold)
$Title.AutoSize = $true; $Title.Location = New-Object Drawing.Point(24, 20)
$Form.Controls.Add($Title)

$Status = New-Object Windows.Forms.Label
$Status.Text = 'Waiting for Floppa Studio to close'
$Status.Font = New-Object Drawing.Font('Segoe UI', 10.5)
$Status.AutoSize = $false; $Status.Size = New-Object Drawing.Size(492, 22); $Status.Location = New-Object Drawing.Point(24, 60)
$Form.Controls.Add($Status)

# The bar: a dark track, a green fill that glides to the real progress, and a light shine running over the fill
$Bar = New-Object Windows.Forms.Panel
$Bar.Location = New-Object Drawing.Point(24, 94); $Bar.Size = New-Object Drawing.Size(492, 18); $Bar.BackColor = $Track
$Form.Controls.Add($Bar)
$Fill = New-Object Windows.Forms.Panel
$Fill.Location = New-Object Drawing.Point(0, 0); $Fill.Size = New-Object Drawing.Size(0, 18); $Fill.BackColor = $Green
$Bar.Controls.Add($Fill)
$Glow = New-Object Windows.Forms.Panel
$Glow.Size = New-Object Drawing.Size(60, 18); $Glow.BackColor = $Shine; $Glow.Location = New-Object Drawing.Point(-60, 0)
$Fill.Controls.Add($Glow)

$Detail = New-Object Windows.Forms.Label
$Detail.Text = ''
$Detail.ForeColor = $Muted; $Detail.Font = New-Object Drawing.Font('Segoe UI', 9.5)
$Detail.AutoSize = $false; $Detail.Size = New-Object Drawing.Size(360, 20); $Detail.Location = New-Object Drawing.Point(24, 120)
$Form.Controls.Add($Detail)

$Pct = New-Object Windows.Forms.Label
$Pct.Text = '0%'; $Pct.TextAlign = 'MiddleRight'
$Pct.Font = New-Object Drawing.Font('Segoe UI', 10.5, [Drawing.FontStyle]::Bold)
$Pct.AutoSize = $false; $Pct.Size = New-Object Drawing.Size(120, 20); $Pct.Location = New-Object Drawing.Point(396, 120)
$Form.Controls.Add($Pct)

$BtnPage = New-Object Windows.Forms.Button
$BtnPage.Text = 'Open download page'; $BtnPage.Size = New-Object Drawing.Size(170, 30); $BtnPage.Location = New-Object Drawing.Point(226, 148)
$BtnPage.FlatStyle = 'Flat'; $BtnPage.BackColor = $Track; $BtnPage.Visible = $false
$BtnPage.Add_Click({ Start-Process 'https://floppastudio.pages.dev/download/' })
$Form.Controls.Add($BtnPage)
$BtnClose = New-Object Windows.Forms.Button
$BtnClose.Text = 'Close'; $BtnClose.Size = New-Object Drawing.Size(110, 30); $BtnClose.Location = New-Object Drawing.Point(406, 148)
$BtnClose.FlatStyle = 'Flat'; $BtnClose.BackColor = $Track; $BtnClose.Visible = $false
$BtnClose.Add_Click({ $Form.Close() })
$Form.Controls.Add($BtnClose)

$script:Target = 0.0; $script:Shown = 0.0; $script:Busy = $true; $script:Failed = $false; $script:ShineX = -60
$Timer = New-Object Windows.Forms.Timer
$Timer.Interval = 15
$Timer.Add_Tick({
    # glide toward the real value (eases out), so the bar fills smoothly instead of jumping
    $script:Shown += ($script:Target - $script:Shown) * 0.12
    if ([math]::Abs($script:Target - $script:Shown) -lt 0.05) { $script:Shown = $script:Target }
    $Fill.Width = [int]([math]::Round($Bar.Width * $script:Shown / 100))
    $Pct.Text = ('{0}%' -f [int][math]::Floor($script:Shown))
    if ($script:Busy -and $Fill.Width -gt 0) {
        $script:ShineX += 7
        if ($script:ShineX -gt $Fill.Width + 60) { $script:ShineX = -60 }
        $Glow.Left = $script:ShineX; $Glow.Visible = $true
    } else { $Glow.Visible = $false }
})
$Timer.Start()

function Pump { [System.Windows.Forms.Application]::DoEvents() }
function Set-Step([string] $Text, [double] $Percent) { $Status.Text = $Text; $script:Target = $Percent; Pump }
function Wait-Ms([int] $Ms) { $End = (Get-Date).AddMilliseconds($Ms); while ((Get-Date) -lt $End) { Pump; Start-Sleep -Milliseconds 15 } }

$Form.Add_Shown({ $Form.Activate() })
# closing the window halfway would leave a half-installed folder: it stays until the update is done or failed
$Form.Add_FormClosing({ param($s, $e) if ($script:Busy -and -not $script:Failed) { $e.Cancel = $true } })
$Form.Show(); Pump

# ---- steps ---------------------------------------------------------------------------------------------------
# progress: closing 0-6, download 6-74, check 74-78, unpack 78-90, install 90-99, start 100
$Ok = $false
try {
    Set-Step 'Waiting for Floppa Studio to close' 1
    # Everything running from the install folder has to be gone, or its files stay locked. The browser engine's helper
    # processes (browser sources, for example a chat overlay page that keeps a live connection) can outlive the main
    # window. Floppa Studio already saved and asked to close for the update, so after 10 seconds whatever is left of it
    # is ended. The one exception: a Floppa Studio window that is still open (a question is waiting, for example
    # "stop the stream?") is never ended, the window asks the user to close it instead.
    $Folder = $Root.TrimEnd('\') + '\'
    function Get-Left { @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($Folder, 'OrdinalIgnoreCase') }) }
    $Started = Get-Date
    while ($true) {
        $Left = Get-Left
        if ($Left.Count -eq 0) { break }
        $Names = ($Left | ForEach-Object { $_.ProcessName + '.exe' } | Select-Object -Unique) -join ', '
        $Open = @($Left | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero -and $_.ProcessName -eq 'FloppaStudio' })
        if ($Open.Count -gt 0) {
            $Status.Text = 'Close Floppa Studio to continue'
            $Detail.Text = 'Floppa Studio is still open'
        } elseif (((Get-Date) - $Started).TotalSeconds -ge 10) {
            $Status.Text = 'Closing what is left of Floppa Studio'
            $Detail.Text = "Ending: $Names"
            $Left | Stop-Process -Force -ErrorAction SilentlyContinue
            Wait-Ms 1000
        } else {
            $Detail.Text = "Still running: $Names"
        }
        Wait-Ms 250
    }
    $Detail.Text = ''
    Set-Step 'Floppa Studio is closed' 6

    $File = 'FloppaStudio-windows-x64.zip'; $WantSha = $Sha.ToLower()
    $Mine = Join-Path $Root 'base.txt'
    if ($Base -and $UpSha -and (Test-Path $Mine) -and ((Get-Content $Mine -Raw).Trim() -eq $Base)) {
        # same browser engine as installed: the small update without it is enough
        $File = 'FloppaStudio-windows-x64-update.zip'; $WantSha = $UpSha.ToLower()
    }
    $Zip = Join-Path $env:TEMP "FloppaStudio-$Version.zip"
    $Tmp = Join-Path $env:TEMP "FloppaStudio-$Version"

    Set-Step 'Downloading' 6
    $Req = [Net.HttpWebRequest]::Create("https://github.com/KianFloppa/floppa-studio/releases/download/v$Version/$File")
    $Req.UserAgent = "FloppaStudio-updater/$Version"
    $Resp = $Req.GetResponse()
    $Total = $Resp.ContentLength
    $In = $Resp.GetResponseStream()
    $Out = [IO.File]::Create($Zip)
    $Buf = New-Object byte[] 262144
    $Done = 0L; $Watch = [Diagnostics.Stopwatch]::StartNew(); $LastUi = 0
    try {
        while (($N = $In.Read($Buf, 0, $Buf.Length)) -gt 0) {
            $Out.Write($Buf, 0, $N); $Done += $N
            if ($Watch.ElapsedMilliseconds - $LastUi -ge 60) {
                $LastUi = $Watch.ElapsedMilliseconds
                $Mb = $Done / 1MB; $Speed = if ($Watch.Elapsed.TotalSeconds -gt 0.3) { $Mb / $Watch.Elapsed.TotalSeconds } else { 0 }
                if ($Total -gt 0) {
                    $Frac = $Done / $Total
                    $Left = if ($Speed -gt 0) { [int][math]::Ceiling(($Total - $Done) / 1MB / $Speed) } else { 0 }
                    $Detail.Text = ('{0:N1} of {1:N1} MB, {2:N1} MB/s, {3} s left' -f $Mb, ($Total / 1MB), $Speed, $Left)
                    $script:Target = 6 + 68 * $Frac
                } else {
                    $Detail.Text = ('{0:N1} MB, {1:N1} MB/s' -f $Mb, $Speed)
                }
                Pump
            }
        }
    } finally { $Out.Dispose(); $In.Dispose(); $Resp.Dispose() }
    $Detail.Text = ('{0:N1} MB in {1:N0} s' -f ($Done / 1MB), [math]::Max(1, $Watch.Elapsed.TotalSeconds))

    Set-Step 'Checking the download' 74
    if ($WantSha -and ((Get-FileHash $Zip -Algorithm SHA256).Hash.ToLower() -ne $WantSha)) {
        throw 'The download is damaged (its SHA-256 does not match). Nothing was changed.'
    }
    Set-Step 'Download checked' 78

    Set-Step 'Unpacking' 78
    if (Test-Path $Tmp) { Remove-Item $Tmp -Recurse -Force }
    $Archive = [IO.Compression.ZipFile]::OpenRead($Zip)
    try {
        $Entries = @($Archive.Entries | Where-Object { -not $_.FullName.EndsWith('/') })
        $i = 0
        foreach ($E in $Entries) {
            $Dest = Join-Path $Tmp ($E.FullName -replace '/', '\')
            New-Item -ItemType Directory -Path (Split-Path $Dest) -Force | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($E, $Dest, $true)
            $i++
            if ($i % 8 -eq 0) { $script:Target = 78 + 12 * $i / $Entries.Count; $Detail.Text = "$i of $($Entries.Count) files"; Pump }
        }
    } finally { $Archive.Dispose() }

    Set-Step 'Installing' 90
    $Files = @(Get-ChildItem $Tmp -Recurse -File)
    $i = 0
    foreach ($F in $Files) {
        $Rel = $F.FullName.Substring($Tmp.Length).TrimStart('\')
        $Dest = Join-Path $Root $Rel
        New-Item -ItemType Directory -Path (Split-Path $Dest) -Force | Out-Null
        for ($Try = 1; ; $Try++) {
            try { Copy-Item -LiteralPath $F.FullName -Destination $Dest -Force; break }
            catch {
                if ($Try -ge 15) { throw "A file is still in use and could not be replaced: $Rel" }
                $Status.Text = 'A file is still in use, trying again'; Wait-Ms 1000
            }
        }
        $i++
        if ($i % 8 -eq 0) { $script:Target = 90 + 9 * $i / $Files.Count; $Detail.Text = "$i of $($Files.Count) files"; $Status.Text = 'Installing'; Pump }
    }
    Remove-Item $Tmp -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $Zip -Force -ErrorAction SilentlyContinue

    $script:Busy = $false
    Set-Step "Done: Floppa Studio $Version. Starting it" 100
    $Detail.Text = 'Your settings, scenes and profiles are kept.'
    $Ok = $true
    Wait-Ms 900
} catch {
    $script:Busy = $false; $script:Failed = $true
    $Title.Text = 'The update did not finish'
    $Status.ForeColor = $Red
    $Status.Text = $_.Exception.Message
    $Detail.Text = 'Your current version still works. The newest version is also on the download page.'
    $Fill.BackColor = $Red
    $BtnPage.Visible = $true; $BtnClose.Visible = $true
}
Remove-Item $Lock -Force -ErrorAction SilentlyContinue

if ($Ok) {
    $Exe = Join-Path $Root 'FloppaStudio.exe'
    if (-not (Test-Path $Exe)) { $Exe = Join-Path $Root 'bin\64bit\FloppaStudio.exe' }
    Start-Process -FilePath $Exe -WorkingDirectory (Split-Path $Exe)
    $Timer.Stop(); $Form.Close()
} else {
    # keep the window open with the error until it is closed
    while ($Form.Visible) { Pump; Start-Sleep -Milliseconds 30 }
}
