# Unpacks the portable ZIP into a new folder and starts the app there with
# made-up people, which connect to nothing. Looks where it writes.
#   ./portable-check.ps1 -Folder portable
param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$zip = @(Get-ChildItem $Folder -Filter *.zip)
if ($zip.Count -ne 1) { throw 'There has to be exactly one ZIP' }
$said = ((Get-Content "$($zip[0].FullName).sha256") -split ' ')[0]
if ($said -ne (Get-FileHash $zip[0].FullName).Hash) { throw 'The checksum is wrong' }

$root = Join-Path ([IO.Path]::GetTempPath()) "portable check $([guid]::NewGuid())"
$elsewhere = "$root/elsewhere"
$usual = "$root/usual"
New-Item -ItemType Directory $elsewhere, "$usual/Local", "$usual/Roaming", "$usual/Temp" | Out-Null
$real = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'WA Glass'
if (Test-Path $real) { throw "$real is there already: only run this where the app was never used" }

# Whatever still goes to the usual places is seen here.
$env:LOCALAPPDATA = (Resolve-Path "$usual/Local").Path
$env:APPDATA = (Resolve-Path "$usual/Roaming").Path
$env:TEMP = $env:TMP = (Resolve-Path "$usual/Temp").Path

function Expand-App($name) {
    Expand-Archive $zip[0].FullName "$root/$name"
    (Resolve-Path "$root/$name/WA Glass Portable").Path
}
function Start-App($app, $report, $seconds) {
    $p = Start-Process "$app/wa-glass.exe" -ArgumentList '--made-up', '--check', "`"$report`"" -WorkingDirectory $elsewhere -PassThru
    $null = $p.Handle
    $ended = $p.WaitForExit($seconds * 1000)
    if (-not $ended) { $p.Kill(); $p.WaitForExit() }
    [pscustomobject]@{ Ended = $ended; Code = $p.ExitCode }
}
function Assert-Nothing-Outside {
    # Windows and the driver of the graphics card name their own files after the exe.
    $ours = @(Get-ChildItem $usual -Recurse -Force | ForEach-Object FullName | Where-Object { $_ -match '(?i)wa.?glass|glass-kit' -and $_ -notmatch '(?i)D3DSCache|CrashDumps' })
    if ($ours -or (Test-Path $real)) { throw "Written outside of Data: $($ours -join ', ')" }
    if (Get-ChildItem $elsewhere -Force) { throw 'Written where it was started from' }
}

'1. It runs, and its data is beside it'
$app = Expand-App one
if (Test-Path "$app/Data") { throw 'The ZIP brings data' }
$run = Start-App $app "$root/one.txt" 120
if (-not $run.Ended -or $run.Code -ne 0 -or -not (Test-Path "$root/one.txt")) { throw "It did not run to its end: $run" }
Get-Content "$root/one.txt"
if (-not (Test-Path "$app/Data/temp" -PathType Container)) { throw 'No Data beside the exe' }
Get-ChildItem "$app/Data" -Recurse -Force | ForEach-Object { $_.FullName.Substring($app.Length) }
Assert-Nothing-Outside

'2. If it cannot write there, it does not start and goes nowhere else'
$app = Expand-App two
Set-Content "$app/Data" 'in the way'
# It says why in a window, which stays until somebody closes it.
$run = Start-App $app "$root/two.txt" 15
if ($run.Ended -and $run.Code -eq 0) { throw 'It ended as if nothing were wrong' }
if (Test-Path "$root/two.txt") { throw 'It started all the same' }
if ((Get-Content "$app/Data") -ne 'in the way') { throw 'It changed what was there' }
Assert-Nothing-Outside

'3. Without the marker it uses the folder of Windows as before'
$app = Expand-App three
Remove-Item "$app/portable.marker"
$run = Start-App $app "$root/three.txt" 120
if (-not $run.Ended -or $run.Code -ne 0) { throw "It did not run to its end: $run" }
if (Test-Path "$app/Data") { throw 'It made Data without the marker' }
if (-not (Test-Path "$env:LOCALAPPDATA/WA Glass" -PathType Container)) { throw 'The usual folder is not there' }
'Everything is where it belongs'
