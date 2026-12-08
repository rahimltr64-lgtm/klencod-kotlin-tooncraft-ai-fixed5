<#
.SYNOPSIS
  Packages the desktop app for Windows x64, or Windows on ARM.
.DESCRIPTION
  Writes, into $env:DIST (default: dist\), for $env:ARCH (x64, the default, or arm64):
    <name>-windows-<arch>.msi            the installer (WiX v5), for every user
    <name>-windows-<arch>-portable.zip   ToonCraft\tooncraft.exe and the licences, to run anywhere
  and leaves the portable folder (ToonCraft\ and what is in it) in $env:PORTABLE_DIR (default:
  target\windows-package\portable), which the test builds hand out as it is.
  <name> is $env:NAME, else tooncraft-<version>. The version is $env:VERSION, else
  tooncraft.version in android\gradle.properties.
  An arm64 build can be made on an x64 PC with Visual Studio's ARM64 build tools.
  The C runtime is linked in (+crt-static), so nothing else needs installing. Needs Rust (MSVC)
  and WiX v5 with its UI and Util extensions ($env:WIX_EXE can name another wix.exe):
    dotnet tool install --global wix --version 5.0.2
    wix extension add -g WixToolset.UI.wixext/5.0.2 WixToolset.Util.wixext/5.0.2
.EXAMPLE
  pwsh packaging/windows/package.ps1
  pwsh packaging/windows/package.ps1 -SkipBuild
  $env:ARCH = 'arm64'; pwsh packaging/windows/package.ps1
#>
param([switch] $SkipBuild)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

function Invoke-Native([string] $What, [scriptblock] $Block) {
  Write-Output "==> $What"
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

$Version = $env:VERSION
if (-not $Version) {
  $line = Get-Content (Join-Path $Root 'android\gradle.properties') | Where-Object { $_ -match '^tooncraft\.version=' } | Select-Object -First 1
  $Version = ($line -replace '^tooncraft\.version=', '').Trim()
}
if (-not $Version) { throw 'no version: set VERSION or tooncraft.version in android\gradle.properties' }
# the MSI's own version is numbers only: a pre-release's suffix is left out
$MsiVersion = ($Version -split '[-+]')[0]
$Name = if ($env:NAME) { $env:NAME } else { "tooncraft-$Version" }
# the machine it is for: its Rust target and the PE header's machine number
$Arch = if ($env:ARCH) { $env:ARCH } else { 'x64' }
if ($Arch -eq 'x64') {
  $Target = 'x86_64-pc-windows-msvc'
  $PeMachine = 0x8664
} elseif ($Arch -eq 'arm64') {
  $Target = 'aarch64-pc-windows-msvc'
  $PeMachine = 0xAA64
} else {
  throw "ARCH must be x64 or arm64, not $Arch"
}
$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist' }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
$Work = Join-Path $TargetDir "windows-package\$Arch"
$PortableDir = if ($env:PORTABLE_DIR) { $env:PORTABLE_DIR } else { Join-Path $TargetDir 'windows-package\portable' }
# WIX_EXE, not WIX: Windows runners set WIX to an old WiX 3's folder
$Wix = if ($env:WIX_EXE) { $env:WIX_EXE } else { 'wix' }
New-Item -ItemType Directory -Force -Path $Dist, $Work | Out-Null
Write-Output "ToonCraft $Version for Windows $Arch ($Name)"

if (-not $SkipBuild) {
  # the C runtime linked in; only for this target, so build scripts and proc-macros are as ever
  Set-Item -Path ('env:CARGO_TARGET_' + ($Target.ToUpper() -replace '-', '_') + '_RUSTFLAGS') -Value '-C target-feature=+crt-static'
  Invoke-Native 'cargo build' { cargo build --release --locked -p tooncraft-desktop --target $Target }
}
$Exe = Join-Path $TargetDir "$Target\release\tooncraft.exe"

# the .exe: for this machine, a windowed program (no console), and needing no Visual C++ runtime
$bytes = [System.IO.File]::ReadAllBytes($Exe)
$pe = [BitConverter]::ToInt32($bytes, 0x3C)
$machine = [BitConverter]::ToUInt16($bytes, $pe + 4)
$subsystem = [BitConverter]::ToUInt16($bytes, $pe + 0x5C)
if ($machine -ne $PeMachine) { throw ('tooncraft.exe is for machine 0x{0:X}, not {1}' -f $machine, $Arch) }
if ($subsystem -ne 2) { throw "tooncraft.exe has PE subsystem $subsystem, not 2 (a window)" }
if ([System.Text.Encoding]::ASCII.GetString($bytes).Contains('VCRUNTIME140.dll')) {
  throw 'tooncraft.exe needs VCRUNTIME140.dll: the C runtime should be linked in (+crt-static)'
}
Write-Output "ok tooncraft.exe: $Arch, a window, no Visual C++ runtime needed"

$Stage = Join-Path $Work 'stage'
Remove-Item -Recurse -Force $Stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
Copy-Item $Exe (Join-Path $Stage 'tooncraft.exe')
foreach ($f in 'LICENSE-MIT', 'LICENSE-APACHE', 'NOTICE', 'ATTRIBUTION.md') { Copy-Item (Join-Path $Root $f) $Stage }

# ---- icon ---------------------------------------------------------------------------------------
# The installer's Start menu shortcut and its entry in Installed apps: the app's icon at every size
# Windows shows (drawn by tools/app-icon/make_icon.py; the .exe carries the same one).
$Icon = [IO.Path]::Combine($Root, 'assets', 'app-icon', 'tooncraft.ico')
if (-not (Test-Path $Icon)) { throw "no app icon at ${Icon}: run tools/app-icon/make_icon.py" }

# ---- MSI ----------------------------------------------------------------------------------------
$Msi = Join-Path $Dist "$Name-windows-$Arch.msi"
Invoke-Native 'wix build' {
  & $Wix build (Join-Path $PSScriptRoot 'tooncraft.wxs') -arch $Arch `
    -ext WixToolset.UI.wixext -ext WixToolset.Util.wixext -culture en-US `
    -d "Version=$MsiVersion" -d "DisplayVersion=$Version" -d "BinDir=$Stage" `
    -d "IconPath=$Icon" -o $Msi
}
Invoke-Native 'wix msi validate' {
  & $Wix msi validate $Msi -intermediateFolder (Join-Path $Work 'msi-validation')
}
# its debug symbols (.wixpdb) aren't handed out
Remove-Item -Force -ErrorAction SilentlyContinue ([IO.Path]::ChangeExtension($Msi, '.wixpdb'))

# ---- portable folder and zip --------------------------------------------------------------------
# ToonCraft\ at the top, so the zip (and the test builds' download of the folder) opens to
# ToonCraft\tooncraft.exe
Remove-Item -Recurse -Force $PortableDir -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $PortableDir | Out-Null
Copy-Item -Recurse $Stage (Join-Path $PortableDir 'ToonCraft')
$Zip = Join-Path $Dist "$Name-windows-$Arch-portable.zip"
Remove-Item -Force $Zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $PortableDir 'ToonCraft') -DestinationPath $Zip

Get-Item $Msi, $Zip | Format-Table Name, Length
