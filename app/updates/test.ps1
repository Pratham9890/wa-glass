# Updates for real: a portable copy and an installed one, forwards and back, and what happens when an update
# is broken. Meant for a throwaway machine. The two apps have to be built with the place and key of this test,
# see .github\workflows\updates.yml.
#   test.ps1 -Old folder -New folder -Key key.pem      each folder has wa-glass.exe and the installer
param([Parameter(Mandatory)] [string] $Old, [Parameter(Mandatory)] [string] $New, [Parameter(Mandatory)] [string] $Key)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
# The usual folder may have a short name there, which no process is listed with.
$root = Join-Path $(if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }) "updates $PID"
$site = Join-Path $root 'site'
$null = New-Item -ItemType Directory "$site\latest\download"
$data = Join-Path $env:LOCALAPPDATA 'WA Glass'
if (Test-Path $data) { throw "$data is there already: only run this where the app was never used." }

function Assert($what, $true_) {
    if (-not $true_) { Show-State; throw "FAILED: $what" }
    "  ok: $what"
}
$script:folder = $null
function Show-State {
    if ($script:folder -and (Test-Path "$script:folder\updates")) {
        Get-ChildItem "$script:folder\updates" -Recurse | ForEach-Object { "  $($_.FullName) $(if (-not $_.PSIsContainer) { $_.Length })" } | Out-Host
        foreach ($f in 'why.txt', 'brought', 'failed') { if (Test-Path "$script:folder\updates\$f") { "  $f`: $(Get-Content -Raw "$script:folder\updates\$f")" | Out-Host } }
    }
    Get-Process wa-glass, helper -ErrorAction Ignore | Format-Table Id, Path | Out-Host
}
function Wait-For($what, [scriptblock] $when, $seconds = 90) {
    $end = (Get-Date).AddSeconds($seconds)
    while (-not (& $when)) {
        if ((Get-Date) -gt $end) { Show-State; throw "FAILED, after $seconds seconds: $what" }
        Start-Sleep -Milliseconds 300
    }
    "  ok: $what"
}
function Get-Sum($file) { try { (Get-FileHash $file -Algorithm SHA256).Hash } catch { '' } }
# The comma keeps it a list, also with one or none in it.
function Get-Running($exe) { , @(Get-Process wa-glass -ErrorAction Ignore | Where-Object { $_.Path -eq $exe }) }
function Close-App($exe) {
    $all = Get-Running $exe
    if ($all.Count -ne 1) { Show-State; throw "FAILED: one app should run, not $($all.Count)" }
    $null = $all[0].Handle
    for ($n = 0; $n -lt 40 -and -not $all[0].HasExited; $n++) { $null = $all[0].CloseMainWindow(); Start-Sleep -Milliseconds 500; $all[0].Refresh() }
    if (-not $all[0].HasExited) { throw 'FAILED: the app does not close' }
}
function Publish($version, $exe, $setup, [switch] $Latest) {
    $to = "$site\download\v$version"
    $null = New-Item -ItemType Directory -Force $to
    Copy-Item $exe "$to\wa-glass.exe"
    Copy-Item $setup "$to\WA-Glass-$version-Setup-x64.exe"
    & "$PSScriptRoot\note.ps1" -Exe "$to\wa-glass.exe" -Setup "$to\WA-Glass-$version-Setup-x64.exe" -Key $Key -Out "$to\update.txt" -Version $version | Out-Null
    # The old app keeps data in another way than the files say that the new one was built from.
    if ($Latest) { Copy-Item "$to\update.txt" "$site\latest\download\update.txt" }
}
# Chats as they were, in a database that the app itself made.
function New-Data($exe, $folder) {
    $null = New-Item -ItemType Directory -Force "$folder\accounts\sample", "$folder\updates"
    foreach ($f in 'messages.db', 'session.db') { $null = New-Item "$folder\accounts\sample\$f" }
    $p = Start-Process $exe @('--bring-data', "`"$folder`"") -PassThru -Wait
    if ($p.ExitCode) { throw "The app made no database: $(Get-Content "$folder\updates\brought")" }
    python "$PSScriptRoot\look.py" "$folder\accounts\sample\messages.db" fill
}
function Get-Data($folder) { python "$PSScriptRoot\look.py" "$folder\accounts\sample\messages.db" }

$oldExe = "$Old\wa-glass.exe"
$newExe = "$New\wa-glass.exe"
$oldSetup = (Get-Item "$Old\*-Setup-x64.exe").FullName
$newSetup = (Get-Item "$New\*-Setup-x64.exe").FullName
$oldSum = Get-Sum $oldExe
$newSum = Get-Sum $newExe
$was = (Get-Item $oldExe).VersionInfo.FileVersion
$is = (Get-Item $newExe).VersionInfo.FileVersion
Publish $is $newExe $newSetup -Latest
# What the older release said about itself, when its data was still of version 1.
Publish $was $oldExe $oldSetup
$store = Join-Path (Split-Path $PSScriptRoot) 'src\store.rs'
$now = [IO.File]::ReadAllText($store)
[IO.File]::WriteAllText($store, ($now -replace '(?m)^pub const VERSION: i64 = \d+;', 'pub const VERSION: i64 = 1;'))
try { Publish $was $oldExe $oldSetup } finally { [IO.File]::WriteAllText($store, $now) }

$server = Start-Process python @('-m', 'http.server', '8123', '--bind', '127.0.0.1', '--directory', "`"$site`"") -PassThru -WindowStyle Hidden
try {
    "A portable copy, from $was to $is, when it quits"
    $home_ = Join-Path $root 'a portable copy'
    $null = New-Item -ItemType Directory $home_
    Copy-Item $oldExe $home_
    $null = New-Item "$home_\portable.marker"
    $exe = "$home_\wa-glass.exe"
    $folder = "$home_\Data"
    New-Data $exe $folder
    Assert 'the data is of version 1' ((Get-Data $folder) -eq 'version 1, chats: Maya')
    $null = Start-Process $exe '--made-up' -PassThru
    Wait-For 'the update is fetched' { Test-Path "$folder\updates\update.txt" }
    Assert 'nothing is changed while the app runs' ((Get-Sum $exe) -eq $oldSum)
    Close-App $exe
    Wait-For 'the new version is there' { (Get-Sum $exe) -eq $newSum -and (Test-Path "$folder\updates\trial") }
    Wait-For 'the helper has ended' { -not (Get-Process helper -ErrorAction Ignore) }
    Assert 'the chats are there, in the new way' ((Get-Data $folder) -eq 'version 2, chats: Maya')
    Assert 'it did not open by itself' (-not (Get-Running $exe))
    $null = Start-Process $exe '--made-up' -PassThru
    Wait-For 'the new version has shown that it works' { -not (Test-Path "$folder\updates\trial") -and -not (Test-Path "$folder\updates\backup") }
    Wait-For 'it runs once' { (Get-Running $exe).Count -eq 1 -and -not (Get-Process helper -ErrorAction Ignore) }
    Close-App $exe

    "Back to $was"
    $null = Start-Process $exe @('--made-up', "--update-back=$was") -PassThru
    Wait-For 'the older version is there, and opened again' { (Get-Sum $exe) -eq $oldSum -and -not (Get-Process helper -ErrorAction Ignore) -and (Get-Running $exe).Count -eq 1 }
    Assert 'it did not fail' (-not (Test-Path "$folder\updates\failed"))
    Assert 'the chats came along, in the old way' ((Get-Data $folder) -eq 'version 1, chats: Maya')
    Assert 'it does not update by itself any more' ((Get-Content "$folder\settings.txt") -contains 'auto update=false')
    Start-Sleep 6
    Assert 'and nothing was fetched' (-not (Test-Path "$folder\updates\update.txt"))
    Close-App $exe

    'Forwards again, with the button'
    (Get-Content "$folder\settings.txt") -replace '^auto update=false$', 'auto update=true' | Set-Content "$folder\settings.txt" -Encoding ascii
    $null = Start-Process $exe @('--made-up', '--update-now') -PassThru
    Wait-For 'the new version is there, and opened again' { (Get-Sum $exe) -eq $newSum -and -not (Get-Process helper -ErrorAction Ignore) -and (Get-Running $exe).Count -eq 1 }
    Assert 'the chats are there' ((Get-Data $folder) -eq 'version 2, chats: Maya')
    Close-App $exe

    'An update that breaks the data and never starts'
    $code = @'
using System; using System.IO;
class Broken { static int Main(string[] a) {
    if (a.Length == 2 && a[0] == "--bring-data") {
        File.WriteAllText(Path.Combine(a[1], "accounts", "sample", "messages.db"), "broken");
        File.WriteAllText(Path.Combine(a[1], "settings.txt"), "broken");
        File.WriteAllText(Path.Combine(a[1], "updates", "brought"), "9.0.0");
        return 0; }
    return 3; } }
'@
    Set-Content "$root\broken.cs" $code
    & "$env:windir\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo "/out:$root\broken.exe" "$root\broken.cs"
    Publish '9.0.0' "$root\broken.exe" "$root\broken.exe" -Latest
    $null = Start-Process $exe @('--made-up', '--update-now') -PassThru
    Wait-For 'the update failed' { Test-Path "$folder\updates\failed" }
    Wait-For 'the version from before is back, and opened again' { (Get-Sum $exe) -eq $newSum -and -not (Get-Process helper -ErrorAction Ignore) -and (Get-Running $exe).Count -eq 1 }
    Assert 'the chats are as they were' ((Get-Data $folder) -eq 'version 2, chats: Maya')
    Assert 'the settings are as they were' ((Get-Content "$folder\settings.txt") -contains 'auto update=true')
    Start-Sleep 6
    Assert 'it is not fetched a second time' (-not (Test-Path "$folder\updates\update.txt"))
    Close-App $exe

    'An update that somebody else made'
    Remove-Item "$folder\updates\failed"
    $note = "$site\latest\download\update.txt"
    [IO.File]::WriteAllText($note, [IO.File]::ReadAllText($note).Replace('9.0.0', '9.0.1'))
    $null = Start-Process $exe '--made-up' -PassThru
    Start-Sleep 8
    Assert 'it is left alone' (-not (Test-Path "$folder\updates\update.txt") -and -not (Test-Path "$folder\updates\new.exe"))
    Close-App $exe

    "An installed copy, from $was to $is"
    Copy-Item "$site\download\v$is\update.txt" $note
    $p = Start-Process $oldSetup '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru -Wait
    Assert 'the older version is installed' ($p.ExitCode -eq 0)
    $exe = Join-Path $env:LOCALAPPDATA 'Programs\WA Glass\wa-glass.exe'
    $folder = $data
    New-Data $exe $folder
    function Get-Listed { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' | Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq 'WA Glass' }).DisplayVersion }
    Assert "Windows lists $was" ((Get-Listed) -eq $was)
    $null = Start-Process $exe @('--made-up', '--update-now') -PassThru
    Wait-For 'the new version is there, and opened again' { (Get-Sum $exe) -eq $newSum -and -not (Get-Process helper -ErrorAction Ignore) -and (Get-Running $exe).Count -eq 1 } 180
    Assert "Windows lists $is" ((Get-Listed) -eq $is)
    Assert 'the chats are there' ((Get-Data $folder) -eq 'version 2, chats: Maya')
    Close-App $exe
    $null = Start-Process $exe @('--made-up', "--update-back=$was") -PassThru
    Wait-For 'the older version is back, and opened again' { (Get-Sum $exe) -eq $oldSum -and -not (Get-Process helper -ErrorAction Ignore) -and (Get-Running $exe).Count -eq 1 } 180
    Assert "Windows lists $was again" ((Get-Listed) -eq $was)
    Assert 'the chats came along' ((Get-Data $folder) -eq 'version 1, chats: Maya')
    Close-App $exe
    'All passed.'
}
finally {
    Stop-Process $server -ErrorAction Ignore
    Get-Process wa-glass, helper -ErrorAction Ignore | Where-Object { $_.Path -like "$root\*" -or $_.Path -like "$env:LOCALAPPDATA\*WA Glass\*" } | Stop-Process -Force
}
