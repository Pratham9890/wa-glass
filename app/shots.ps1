# Takes the pictures of every part of src/shots.rs at the same time and prints
# the reports. Every part starts fresh.
#   powershell -NoProfile -ExecutionPolicy Bypass -File shots.ps1 [-To pictures] [-Sizes 1240x820,900x600] [-Parts seventh,ninth] [-Exe target\release\wa-glass.exe]
param([string]$To = 'pictures', [string]$Sizes = '1240x820,900x600', [string]$Parts = 'first,second,third,fourth,side,notch,fifth,sixth,seventh,eighth,ninth,tenth,eleventh,twelfth,thirteenth,fourteenth,calls', [string]$Exe = 'target\release\wa-glass.exe')
$runs = foreach ($size in $Sizes -split ',') {
    foreach ($part in $Parts -split ',') {
        $folder = Join-Path $To "$size\$part"
        $env:SHOTS_ONLY = if ($part -eq 'first') { '' } else { $part }
        $p = Start-Process -FilePath $Exe -ArgumentList '--shots', "`"$folder`"", '--size', $size -PassThru -WindowStyle Hidden
        [pscustomobject]@{ Folder = $folder; Process = $p }
    }
}
Remove-Item Env:SHOTS_ONLY -ErrorAction SilentlyContinue
$bad = 0
foreach ($r in $runs) {
    $r.Process.WaitForExit()
    "== $($r.Folder)"
    $report = Get-Content -Encoding utf8 (Join-Path $r.Folder 'report.txt')
    $report | Where-Object { $_ -notmatch 'lie on top|never stops' }
    if ($report -match '^STOPPED') { $bad++ }
}
if ($bad) { "$bad of $(@($runs).Count) stopped"; exit 1 }
"all $(@($runs).Count) went through"
