# Starts the real window in side mode with made-up people, minimizes it as
# Windows does, and looks whether it stays, out of the taskbar and Alt+Tab.
#   powershell -NoProfile -ExecutionPolicy Bypass -File side-check.ps1 [-Exe target\release\wa-glass.exe]
param([string]$Exe = 'target\release\wa-glass.exe')
$ErrorActionPreference = 'Stop'
Add-Type -Namespace Win -Name Api -MemberDefinition @'
[DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int n);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int how);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string kind, string title);
'@
$crash = Join-Path $env:LOCALAPPDATA 'WA Glass\crash.txt'
$before = if (Test-Path $crash) { (Get-Item $crash).LastWriteTimeUtc } else { $null }
$report = Join-Path ([IO.Path]::GetTempPath()) "wa-glass side $PID.txt"
# It goes aside after a second and ends by itself. Without a graphics card it
# draws only about once a second, so it gets some time.
$p = Start-Process -FilePath (Resolve-Path $Exe) -ArgumentList '--check', "`"$report`"", '--seconds', '40', '--made-up', '--aside', '--stand-in' -PassThru
$null = $p.Handle
$tool, $app = 0x80, 0x40000
$h, $aside, $minimized, $seen, $wrong = [IntPtr]::Zero, 0, 0, 0, @()
$clock = [Diagnostics.Stopwatch]::StartNew()
while (-not $p.HasExited -and $clock.Elapsed.TotalSeconds -lt 90) {
    Start-Sleep -Milliseconds 100
    if ($h -eq [IntPtr]::Zero) { $h = [Win.Api]::FindWindowW([NullString]::Value, 'WA Glass'); continue }
    $style = [Win.Api]::GetWindowLongW($h, -20)
    if (-not ($style -band $tool)) { continue }
    $aside++
    if ($style -band $app) { $wrong += 'it still asks for a button in the taskbar' }
    # Several times, in every state it goes through.
    if ($aside % 20 -eq 0) {
        [void][Win.Api]::ShowWindowAsync($h, 6)
        $minimized++
        $iconic = $false
        foreach ($n in 1..100) {
            Start-Sleep -Milliseconds 50
            $now = [Win.Api]::IsIconic($h)
            if ($iconic -and -not $now) { break }
            $iconic = $iconic -or $now
            if (-not $iconic -and $n -ge 40) { break }
        }
        $seen += [int]$iconic
        if (-not $p.HasExited -and [Win.Api]::IsWindowVisible($h) -and [Win.Api]::IsIconic($h)) { $wrong += 'it stayed minimized without a button' }
    }
}
if (-not $p.HasExited) { $p.Kill(); $wrong += 'it did not end' }
elseif ($p.ExitCode) { $wrong += "it ended with $($p.ExitCode)" }
if (-not $minimized) { $wrong += 'it never was in side mode' }
if ((Test-Path $crash) -and (Get-Item $crash).LastWriteTimeUtc -ne $before) { $wrong += "it crashed: $(Get-Content -Raw $crash)" }
"side mode seen $aside times, minimized $minimized times, caught while it was minimized $seen times"
if (Test-Path $report) { Get-Content $report; Remove-Item $report }
if ($wrong) { $wrong | Sort-Object -Unique; exit 1 }
'it stays, without a button in the taskbar'
