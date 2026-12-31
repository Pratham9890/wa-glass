# Makes the ZIP of the portable edition from a finished exe, and its checksum.
# Only the files named here go in, so nothing private can get into it.
#   ./portable.ps1 -Exe target/release/wa-glass.exe -Out portable
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$version = [regex]::Match((Get-Content "$PSScriptRoot/Cargo.toml" -Raw), '(?ms)^\[package\].*?^version = "([^"]+)"').Groups[1].Value
if (-not $version) { throw 'No version in Cargo.toml' }

# The exe has to work on a PC without the Visual C++ runtime.
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Resolve-Path $Exe)))
if ($text -match '(?i)(vcruntime|msvcp)\d+(_\d)?\.dll') { throw "The exe needs $($Matches[0])" }

if (Test-Path $Out) { throw "$Out is there already" }
$home_ = "WA Glass Portable"
$files = [ordered]@{
    "wa-glass.exe"                     = $Exe
    "licenses/THIRD-PARTY.txt"         = "$PSScriptRoot/art/licenses.txt"
    "licenses/rust-glass-MIT.txt"      = "$PSScriptRoot/vendor/rust-glass/LICENSE-MIT"
    "licenses/rust-glass-Apache.txt"   = "$PSScriptRoot/vendor/rust-glass/LICENSE-APACHE"
    "licenses/Instrument-Sans-OFL.txt" = "$PSScriptRoot/art/font/OFL.txt"
}
$stage = Join-Path $Out "stage/$home_"
New-Item -ItemType Directory -Force "$stage/licenses" | Out-Null
foreach ($f in $files.GetEnumerator()) { Copy-Item -LiteralPath $f.Value -Destination "$stage/$($f.Key)" }
Set-Content -Encoding ascii "$stage/portable.marker" 'Keep this file beside wa-glass.exe: it makes the app keep all its data in the folder Data here.'

$name = "WA-Glass-$version-portable-windows-x64.zip"
$zip = Join-Path $Out $name
Compress-Archive -LiteralPath $stage -DestinationPath $zip -CompressionLevel Optimal
Remove-Item -Recurse -Force (Join-Path $Out 'stage')

# What is really in it, not what should be.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $zip))
try { $found = @($archive.Entries | ForEach-Object { $_.FullName.Replace('\', '/') } | Where-Object { -not $_.EndsWith('/') }) }
finally { $archive.Dispose() }
$wanted = @(@($files.Keys) + 'portable.marker' | ForEach-Object { "$home_/$_" })
$wrong = Compare-Object $wanted $found
if ($wrong) { throw "The ZIP has other files than it should: $($wrong | Out-String)" }

$hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$((Resolve-Path $zip).Path).sha256", "$hash *$name`n")
$found
"$hash  $name"
