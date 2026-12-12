# Release packager: builds GTA6RPC.exe and plugin\telemetry.asi, stages
# dist\GTA6RPC-<version>-win64\ and zips it. Needs the ViceHook SDK folder
# (default: ViceHook-0.6.1-windows-x64 in repo root) and g++ on PATH.
# Without the SDK folder, an existing plugin\telemetry.asi is reused.
param([string]$SdkPath = "ViceHook-0.6.1-windows-x64")
$ErrorActionPreference = "Stop"

$root = (Get-Item $PSScriptRoot).Parent.FullName
Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    if (Test-Path "$SdkPath\SDK\lib\ViceHook.lib") {
        g++ -O2 -std=c++17 -shared -static -I "$SdkPath\SDK\inc" plugin\telemetry.cpp `
            "$SdkPath\SDK\lib\ViceHook.lib" -o plugin\telemetry.asi
        if ($LASTEXITCODE -ne 0) { throw "plugin build failed" }
    } elseif (Test-Path plugin\telemetry.asi) {
        Write-Host "SDK not found at $SdkPath; reusing existing plugin\telemetry.asi"
    } else {
        throw "ViceHook SDK not found and no plugin\telemetry.asi to reuse"
    }

    $version = (Select-String '^version\s*=' Cargo.toml).Line -replace '.*"(.*)"', '$1'
    $stage = Join-Path $root "dist\GTA6RPC-$version-win64"
    New-Item -ItemType Directory -Force $stage | Out-Null
    Remove-Item (Join-Path $stage README.md) -ErrorAction SilentlyContinue
    Copy-Item target\release\gta6rpc.exe (Join-Path $stage GTA6RPC.exe) -Force
    Copy-Item plugin\telemetry.asi $stage -Force
    Remove-Item (Join-Path $stage "optional-telemetry") -Recurse -Force -ErrorAction SilentlyContinue
    Copy-Item config.example.json $stage -Force
    Copy-Item INSTALL.txt $stage -Force
    $zip = Join-Path $root "dist\GTA6RPC-$version-win64.zip"
    Compress-Archive -Path "$stage\*" -DestinationPath $zip -Force
    Write-Host "Wrote $zip"
} finally {
    Pop-Location
}
