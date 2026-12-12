<#
.SYNOPSIS
  A Vela Windows-telepítője: dist\Vela-Setup-<verzió>.exe és mellé a .sha256.

.DESCRIPTION
  1. flutter build windows --release (az app-windows mappában). Ha a VELA_ASIO_SDK az ASIO SDK
     mappájára mutat, az ASIO is befordul; ilyen buildet csak saját használatra készítünk (az
     SDK licence miatt). A nyilvános kiadás ASIO nélkül készül.
  2. cargo build --release -p vela-setup: a telepítő váza (vela-setup.exe) és a csomagoló
     (vela-pack.exe).
  3. vela-pack: a Windows-build mappája tömörítve a váz végére kerül, mellé az ellenőrzőösszeg.

  A verzió az app-windows\pubspec.yaml-ból jön (egy teszt ellenőrzi, hogy egyezik a
  lib\src\version.dart-tal). Kell hozzá: flutter és cargo a PATH-on.

.PARAMETER SkipFlutter
  A Flutter-build kihagyása (ha az app már le van fordítva).

.EXAMPLE
  .\scripts\windows-telepito.ps1
#>
param([switch]$SkipFlutter)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$pubspec = Get-Content -Raw -Encoding UTF8 (Join-Path $root 'app-windows\pubspec.yaml')
if ($pubspec -notmatch '(?m)^version:\s*([0-9]+\.[0-9]+\.[0-9]+)') { throw 'A pubspec.yaml-ban nincs verzió.' }
$version = $Matches[1]
$build = Join-Path $root 'app-windows\build\windows\x64\runner\Release'
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$dist = Join-Path $root 'dist'

function Invoke-Step([string]$name, [scriptblock]$block) {
  Write-Host "== $name" -ForegroundColor Cyan
  & $block
  if ($LASTEXITCODE -ne 0) { throw "${name}: hiba ($LASTEXITCODE)" }
}

if (-not $SkipFlutter) {
  if ($env:VELA_ASIO_SDK) { Write-Warning 'A VELA_ASIO_SDK meg van adva: ASIO-s build, csak saját használatra (nem nyilvános kiadásnak).' }
  Push-Location (Join-Path $root 'app-windows')
  try { Invoke-Step 'Flutter: Windows-build' { flutter build windows --release } } finally { Pop-Location }
}
if (-not (Test-Path (Join-Path $build 'vela.exe'))) { throw "Nincs vela.exe itt: $build" }

Push-Location $root
try { Invoke-Step 'Rust: telepítőváz és csomagoló' { cargo build --release -p vela-setup } } finally { Pop-Location }

New-Item -ItemType Directory -Force $dist | Out-Null
$out = Join-Path $dist "Vela-Setup-$version.exe"
Invoke-Step 'Csomagolás' {
  & (Join-Path $target 'release\vela-pack.exe') --stub (Join-Path $target 'release\vela-setup.exe') --dir $build --out $out
}
Write-Host "Kész: $out" -ForegroundColor Green
Write-Host "      $out.sha256" -ForegroundColor Green
