# Release packager: builds GTA6RPC.exe and plugin\telemetry.asi, stages
# dist\GTA6RPC-<version>-win64\ and zips it. The ViceHook SDK is vendored
# in third_party\vicehook-sdk; building the plugin needs g++ on PATH.
# Without the vendored SDK, an existing plugin\telemetry.asi is reused.
param([string]$SdkPath = "third_party\vicehook-sdk")
$ErrorActionPreference = "Stop"

$root = (Get-Item $PSScriptRoot).Parent.FullName
Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    if (Test-Path "$SdkPath\lib\ViceHook.lib") {
        g++ -O2 -std=c++17 -shared -static -I "$SdkPath\inc" plugin\telemetry.cpp `
            "$SdkPath\lib\ViceHook.lib" -o plugin\telemetry.asi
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
