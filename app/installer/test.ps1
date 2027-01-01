# Installs, upgrades and removes WA Glass for real, for the user who runs it. Meant for a throwaway machine:
# it stops when WA Glass or its data is there already.
#   test.ps1 -New setup.exe -Old older-setup.exe -Exe wa-glass.exe [-Start] [-Standard]
# -Start also runs the installed app with made-up people. -Standard insists on a user who is no administrator.
param(
    [Parameter(Mandatory)] [string] $New,
    [Parameter(Mandatory)] [string] $Old,
    [Parameter(Mandatory)] [string] $Exe,
    [switch] $Start,
    [switch] $Standard
)
$ErrorActionPreference = 'Stop'
# Validate the test account's profile against the process token.
if ($Standard) {
    $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $key = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid"
    $root = Get-ItemPropertyValue -LiteralPath $key -Name ProfileImagePath
    if (-not $root -or -not (Test-Path -LiteralPath $root -PathType Container)) {
        throw "Missing Windows profile for $sid."
    }
    # A fresh non-interactive logon has no Explorer to create the Desktop.
    $null = [IO.Directory]::CreateDirectory((Join-Path $root 'Desktop'))
    $env:USERPROFILE = $root
    $env:LOCALAPPDATA = Join-Path $root 'AppData\Local'
    $env:APPDATA = Join-Path $root 'AppData\Roaming'
}
# A new account started without Explorer may not have its shell folders yet.
function Get-ProfileFolder([Environment+SpecialFolder] $Name) {
    $path = [Environment]::GetFolderPath($Name, [Environment+SpecialFolderOption]::Create)
    if (-not $path -and $Standard -and $Name -eq 'DesktopDirectory') {
        $path = Join-Path $root 'Desktop'
    }
    if (-not $path) { throw "Windows could not initialize $Name for $([Environment]::UserName)." }
    if ($Standard -and -not $path.StartsWith("$root\", [StringComparison]::OrdinalIgnoreCase)) {
        throw "$Name resolved outside the standard user's profile: $path"
    }
    return $path
}
$local = Get-ProfileFolder LocalApplicationData
if ($Standard) {
    # The parent runner's temporary directory may be inaccessible to this user.
    $env:TEMP = $env:TMP = Join-Path $local 'Temp'
    $null = [IO.Directory]::CreateDirectory($env:TEMP)
}
$app = Join-Path $local 'Programs\WA Glass'
$installed = Join-Path $app 'wa-glass.exe'
$data = Join-Path $local 'WA Glass'
$menu = Join-Path (Get-ProfileFolder Programs) 'WA Glass.lnk'
$desktop = Join-Path (Get-ProfileFolder DesktopDirectory) 'WA Glass.lnk'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$toasts = 'HKCU:\Software\Classes\AppUserModelId\WA Glass'
$order = "`"$installed`" --hidden"
$logs = Join-Path ([IO.Path]::GetTempPath()) "wa-glass-installer-$PID"
$null = New-Item -ItemType Directory $logs

function Assert($what, $true_) {
    if (-not $true_) { throw "FAILED: $what" }
    "  ok: $what"
}
function Invoke-Quiet($file, [string[]] $more) {
    $log = Join-Path $logs "$([guid]::NewGuid()).txt"
    $p = Start-Process $file (@('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$log`"") + $more) -PassThru
    $null = $p.Handle
    if (-not $p.WaitForExit(180000)) { $p.Kill(); Get-Content $log -Tail 40 | Out-Host; throw "$file did not end" }
    if ($p.ExitCode) { Get-Content $log -Tail 15 -ErrorAction Ignore | Out-Host }
    $p.ExitCode
}
function Get-Entry([string] $hive = 'HKCU') {
    @("${hive}:\Software\Microsoft\Windows\CurrentVersion\Uninstall", "${hive}:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall") |
        Where-Object { Test-Path $_ } | Get-ChildItem | Get-ItemProperty | Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq 'WA Glass' }
}
function Get-Hash($file) { (Get-FileHash $file -Algorithm SHA256).Hash }
function Get-Target($link) { (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath }
function Get-Autostart { (Get-ItemProperty $run -ErrorAction Ignore).'WA Glass' }
function Set-Autostart($value) {
    if (-not (Test-Path $run)) { $null = New-Item $run -Force }
    Set-ItemProperty $run 'WA Glass' $value
}
function Test-Data { (Get-Hash $kept[0]) -eq $before[0] -and (Get-Hash $kept[1]) -eq $before[1] }
function Uninstall {
    $code = Invoke-Quiet (Join-Path $app 'unins000.exe')
    # The uninstaller takes itself away a moment after it ended.
    for ($i = 0; $i -lt 60 -and (Test-Path $app); $i++) { Start-Sleep -Milliseconds 500 }
    $code
}

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"User $([Environment]::UserName), administrator: $admin, app folder: $app"
if ($Standard -and $admin) { throw 'This user is an administrator.' }
if ((Test-Path $data) -or (Test-Path $app) -or (Get-Entry) -or (Get-Autostart)) { throw 'WA Glass is on this PC already. This test would change it.' }

'The checksum'
$said, $named = (Get-Content "$New.sha256") -split '\s+'
Assert 'it belongs to the installer' ($said -eq (Get-Hash $New) -and $named -eq (Split-Path -Leaf $New))
$version = (Get-Item $New).VersionInfo.ProductVersion.Trim()

# Stands in for chats and a login, nothing real.
$kept = @((Join-Path $data 'accounts\sample\messages.db'), (Join-Path $data 'settings.txt'))
$null = New-Item -ItemType Directory (Split-Path $kept[0])
Set-Content $kept[0] 'sample messages'
$setting = 'installer-test=preserve'
Set-Content $kept[1] $setting -Encoding ascii
$before = $kept | ForEach-Object { Get-Hash $_ }

'A portable copy is left alone'
$portable = Join-Path $logs 'portable'
$null = New-Item -ItemType Directory $portable
$null = New-Item (Join-Path $portable 'portable.marker')
Assert 'the installer refuses its folder' ((Invoke-Quiet $New @("/DIR=`"$portable`""))[-1] -ne 0)
Assert 'nothing was put there' ((Get-ChildItem $portable).Count -eq 1 -and -not (Get-Entry))

'Clean install of the older version'
Assert 'it ends well' ((Invoke-Quiet $Old) -eq 0)
Assert 'the older exe is there' ((Test-Path $installed) -and (Get-Hash $installed) -ne (Get-Hash $Exe))
Assert 'Windows lists version 0.9.0 for this user' (@(Get-Entry).Count -eq 1 -and (Get-Entry).DisplayVersion -eq '0.9.0')
Assert 'nothing is listed for the whole PC' (-not (Get-Entry 'HKLM'))
Assert 'the Start menu opens it' ((Get-Target $menu) -eq $installed)
Assert 'no desktop shortcut unasked' (-not (Test-Path $desktop))
Assert 'it does not start with Windows unasked' (-not (Get-Autostart))

'While the app runs'
Set-Autostart $order
$mutex = [Threading.Mutex]::new($false, 'glass-kit WA Glass')
$was = Get-Hash $installed
Assert 'no upgrade' ((Invoke-Quiet $New)[-1] -ne 0 -and (Get-Hash $installed) -eq $was)
Assert 'no uninstall' ((Invoke-Quiet (Join-Path $app 'unins000.exe'))[-1] -ne 0 -and (Test-Path $installed))
$mutex.Dispose()

"Upgrade to $version"
Assert 'it ends well' ((Invoke-Quiet $New) -eq 0)
Assert 'the exe is the one that was built' ((Get-Hash $installed) -eq (Get-Hash $Exe))
Assert 'one entry, with the new version' (@(Get-Entry).Count -eq 1 -and (Get-Entry).DisplayVersion -eq $version)
Assert 'starting with Windows stays on' ((Get-Autostart) -eq $order)
Assert 'the notices are there' ((Get-ChildItem (Join-Path $app 'licenses')).Count -eq 2 -and
    (Get-Item (Join-Path $app 'licenses\*') | Where-Object Length -gt 10000).Count -eq 2)
Assert 'no portable.marker' (-not (Get-ChildItem $app -Recurse -Filter 'portable.marker'))
Assert 'the data is as it was' (Test-Data)

'Going back'
Assert 'the older installer refuses' ((Invoke-Quiet $Old)[-1] -ne 0)
Assert 'the newer version stays' ((Get-Hash $installed) -eq (Get-Hash $Exe) -and (Get-Entry).DisplayVersion -eq $version)

Assert 'the refused downgrade preserves both files' (Test-Data)
if ($Start) {
    'The installed app, with made-up people and no connection'
    $report = Join-Path $logs 'check.txt'
    $p = Start-Process $installed @('--made-up', '--check', "`"$report`"") -PassThru
    $null = $p.Handle
    if (-not $p.WaitForExit(120000)) { $p.Kill(); throw 'FAILED: the app did not end by itself' }
    Assert 'it ran and wrote its report' ($p.ExitCode -eq 0 -and (Test-Path $report))
    Get-Content $report
    # First launch can add settings. Only accept that rewrite if the original entry survives.
    Assert 'startup keeps the sample setting' ((Get-Content $kept[1]) -ccontains $setting)
    Assert 'startup leaves the database untouched' ((Get-Hash $kept[0]) -eq $before[0])
    $before[1] = Get-Hash $kept[1]
    Assert 'it did not crash' (-not (Test-Path (Join-Path $data 'crash.txt')))
}

'Uninstall'
$null = New-Item $toasts -Force
Assert 'it ends well' ((Uninstall) -eq 0)
Assert 'the program folder is gone' (-not (Test-Path $app))
Assert 'the shortcut is gone' (-not (Test-Path $menu))
Assert 'Windows no longer lists it' (-not (Get-Entry))
Assert 'it no longer starts with Windows' (-not (Get-Autostart))
Assert 'its name for notifications is gone' (-not (Test-Path $toasts))
Assert 'the data is as it was' (Test-Data)

"Clean install of $version, with a desktop shortcut"
Assert 'it ends well' ((Invoke-Quiet $New @('/TASKS=desktopicon')) -eq 0)
Assert 'both shortcuts open it' ((Get-Target $menu) -eq $installed -and (Get-Target $desktop) -eq $installed)
Assert 'the data from before is still there' (Test-Data)
$other = '"C:\Another copy\wa-glass.exe" --hidden'
Set-Autostart $other
Assert 'installing it again ends well' ((Invoke-Quiet $New) -eq 0)
Assert 'the desktop shortcut is still there' (Test-Path $desktop)
Assert 'uninstall ends well' ((Uninstall) -eq 0)
Assert 'everything is gone' (-not (Test-Path $app) -and -not (Test-Path $menu) -and -not (Test-Path $desktop) -and -not (Get-Entry))
Assert 'another copy still starts with Windows' ((Get-Autostart) -eq $other)
Assert 'the data is as it was' (Test-Data)

Remove-ItemProperty $run 'WA Glass'
Remove-Item -Recurse $data, $logs
'All passed.'
