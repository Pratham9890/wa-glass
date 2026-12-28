# Runs cargo for WA Glass with the Rust tools Forgepost already uses, but its own build folder.
# Usage: .\cargo.ps1 build --release
$t = if ($env:WA_GLASS_TOOLS) { $env:WA_GLASS_TOOLS } else { "$env:USERPROFILE\forgepost-build-tools" }
$env:RUSTUP_HOME = "$t\rustup"
$env:CARGO_HOME = "$t\cargo"
$env:CARGO_TARGET_DIR = "$PSScriptRoot\target"
$env:PATH = "$t\cargo\bin;$t\as;$env:PATH"
$env:WINDRES = "$t\w64devkit\bin\windres.exe"
$env:CC_x86_64_pc_windows_gnu = "$t\w64devkit\bin\gcc.exe"
$env:AR_x86_64_pc_windows_gnu = "$t\w64devkit\bin\ar.exe"
# Opus (voice messages and calls) is built with cmake.
$env:CMAKE = "$t\w64devkit\bin\cmake.exe"
$env:CMAKE_GENERATOR = "Ninja"
$env:CMAKE_PROGRAM_PATH = "$t\w64devkit\bin"
$env:CC = $env:CC_x86_64_pc_windows_gnu
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'
# PowerShell swallows the -- before the arguments of the app, so it is put back.
$a = @($args)
$i = 0
while ($i -lt $a.Count -and $a[$i] -notin '--', '--shots', '--check') { $i++ }
if ($i -gt 0 -and $i -lt $a.Count -and $a[$i] -ne '--') { $a = @($a[0..($i - 1)]) + '--' + @($a[$i..($a.Count - 1)]) }
Push-Location $PSScriptRoot
try { & "$t\cargo\bin\cargo.exe" @a; $code = $LASTEXITCODE } finally { Pop-Location }
exit $code
