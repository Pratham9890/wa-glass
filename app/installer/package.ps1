# Packs target\release\wa-glass.exe into an installer with its notices and a checksum. Build the exe first.
#   package.ps1 -Compiler ISCC.exe -Out folder
# -Older makes an installer that pretends to be version 0.9.0, only for test.ps1.
param(
    [Parameter(Mandatory)] [string] $Compiler,
    [Parameter(Mandatory)] [string] $Out,
    [switch] $Older
)
$ErrorActionPreference = 'Stop'
$app = Split-Path $PSScriptRoot
$exe = Join-Path $app 'target\release\wa-glass.exe'
$Out = (New-Item -ItemType Directory -Force $Out).FullName

$cargo = Get-Content -Raw (Join-Path $app 'Cargo.toml')
if ($cargo -notmatch '(?m)^name = "wa-glass"\r?\nversion = "(\d+\.\d+\.\d+)"') { throw 'Cargo.toml has no version for wa-glass.' }
$version = $Matches[1]
$inside = (Get-Item $exe).VersionInfo.FileVersion
if ($inside -ne $version) { throw "Cargo.toml says $version, but the exe says '$inside'. Change art\exe.rc too." }

# Every package in the exe has to be in the notices.
$notices = Get-Content -Raw (Join-Path $app 'art\licenses.txt')
$tree = cargo +stable tree --locked --manifest-path (Join-Path $app 'Cargo.toml') -p wa-glass -e normal --prefix none -f '{p}'
if ($LASTEXITCODE) { throw 'cargo tree failed.' }
$packages = $tree | Where-Object { $_ -match '^\S+ v\d' -and $_ -notmatch '\([A-Za-z]:\\' } |
    ForEach-Object { $_ -replace '^(\S+) v(\S+).*$', '$1 $2' } | Sort-Object -Unique
$missing = @($packages | Where-Object { -not $notices.Contains("`n${_}: ") })
if ($packages.Count -lt 100) { throw "Only $($packages.Count) packages found, that can't be right." }
if ($missing) { throw "Run licenses.py, art\licenses.txt lacks: $($missing -join ', ')" }
"$($packages.Count) packages, all in the notices."

$sysroot = rustc +stable --print sysroot
$rust = Join-Path $sysroot 'share\doc\rust\COPYRIGHT-library.html'
if (-not (Test-Path $rust)) { throw "Rust has no notices at $rust" }

if ($Older) {
    # Other bytes at the end change nothing in how it runs, but tell the two apart.
    $version = '0.9.0'
    $changed = Join-Path $Out 'older.exe'
    [IO.File]::WriteAllBytes($changed, [IO.File]::ReadAllBytes($exe) + [byte[]](1, 2, 3, 4))
    $exe = $changed
}
& $Compiler /Qp "/DAppVersion=$version" "/DExeFile=$exe" "/DRustNotices=$rust" "/DOutputDir=$Out" (Join-Path $PSScriptRoot 'wa-glass.iss')
if ($LASTEXITCODE) { throw 'Inno Setup failed.' }

$setup = Join-Path $Out "WA-Glass-$version-Setup-x64.exe"
$hash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$setup.sha256", "$hash  $(Split-Path -Leaf $setup)`n")
"$hash  $setup"
