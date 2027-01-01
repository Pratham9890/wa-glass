# Writes update.txt, which tells every copy of the app about a release: what is in it, and the signature.
#   note.ps1 -Exe wa-glass.exe -Setup WA-Glass-1.1.0-Setup-x64.exe -Key key.pem -Out update.txt
# -Version is only for tests. The public half of the key is art\update-key.txt.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Setup,
    [Parameter(Mandatory)] [string] $Key,
    [Parameter(Mandatory)] [string] $Out,
    [string] $Version
)
$ErrorActionPreference = 'Stop'
$app = Split-Path $PSScriptRoot
function Find-Number($file, $pattern) {
    if ((Get-Content -Raw (Join-Path $app $file)) -notmatch $pattern) { throw "$file has no $pattern" }
    $Matches[1]
}
if (-not $Version) { $Version = Find-Number 'Cargo.toml' '(?m)^name = "wa-glass"\r?\nversion = "(\d+\.\d+\.\d+)"' }
function Get-Item_($file) {
    [ordered]@{ name = Split-Path -Leaf $file; size = (Get-Item $file).Length; sha256 = (Get-FileHash $file -Algorithm SHA256).Hash.ToLower() }
}
$note = [ordered]@{
    format = 1
    version = $Version
    exe = Get-Item_ $Exe
    setup = Get-Item_ $Setup
    data = [int] (Find-Number 'src\store.rs' '(?m)^pub const VERSION: i64 = (\d+);')
    login = [int] (Find-Number 'src\link.rs' '(?m)^pub const LOGIN: u32 = (\d+);')
    log = [IO.File]::ReadAllText((Join-Path $app 'CHANGELOG.md')).Replace("`r`n", "`n")
}
$openssl = (Get-Command openssl -ErrorAction Ignore).Source
if (-not $openssl) { $openssl = "$env:ProgramFiles\Git\usr\bin\openssl.exe" }
$text = "$Out.text"
$sign = "$Out.sign"
$utf8 = [Text.UTF8Encoding]::new($false)
[IO.File]::WriteAllText($text, ($note | ConvertTo-Json -Depth 4 -Compress), $utf8)
& $openssl pkeyutl -sign -rawin -inkey $Key -in $text -out $sign
if ($LASTEXITCODE) { throw 'It was not signed.' }
$hex = -join ([IO.File]::ReadAllBytes($sign) | ForEach-Object { $_.ToString('x2') })
if ($hex.Length -ne 128) { throw 'The signature has the wrong length.' }
[IO.File]::WriteAllText($Out, "$hex`n" + [IO.File]::ReadAllText($text, $utf8), $utf8)
Remove-Item $text, $sign
"$Out is about version $Version."
