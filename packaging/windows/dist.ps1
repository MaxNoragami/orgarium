# Build the release and pack it as the installer
# target\dist\orgarium-VERSION-x86_64-windows-setup.exe. Needs Inno Setup 6
# or 7; set ISCC to its ISCC.exe if it is not in Program Files.
#Requires -Version 7.3
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Join-Path $PSScriptRoot .. ..)

$iscc = $env:ISCC
if (-not $iscc) {
    $iscc = Get-ChildItem "$env:ProgramFiles\Inno Setup *\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup *\ISCC.exe" -ErrorAction SilentlyContinue |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not $iscc) { throw 'Install Inno Setup 6 or 7, or set ISCC to its ISCC.exe.' }

# The same program twice: the console build for the PATH, then the GUI
# build for the Start menu, which overwrites it in target\release.
$exe = Join-Path target release orgarium.exe
cargo build --release --locked -p app --bin orgarium
$version = (& $exe --version).Split(' ')[1]
$name = "orgarium-$version-x86_64-windows"
$stage = Join-Path target dist $name
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory (Join-Path $stage bin) | Out-Null
Copy-Item $exe (Join-Path $stage bin orgarium.exe)
cargo build --release --locked -p app --bin orgarium --features windows-gui
Copy-Item $exe (Join-Path $stage Orgarium.exe)
Copy-Item LICENSE $stage

$dist = Resolve-Path (Join-Path target dist)
& $iscc /Q "/DAppVersion=$version" "/DStage=$(Resolve-Path $stage)" "/O$dist" "/F$name-setup" (Join-Path packaging windows orgarium.iss)
Join-Path target dist "$name-setup.exe"
