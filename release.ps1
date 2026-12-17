# Packs StreamingGames.exe, the word lists, the Chrome extension (Stripchat), README.txt and CREDITS.txt into
# release\StreamingGames-v<version>.zip (no settings.json, so no channels or tokens).
# Run .\build.ps1 first. Usage:  .\release.ps1
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$m = [regex]::Match([IO.File]::ReadAllText("$PSScriptRoot\Cargo.toml"), '(?m)^version\s*=\s*"([^"]+)"')
$version = $m.Groups[1].Value
$exe = "$PSScriptRoot\target\release\StreamingGames.exe"
if (-not (Test-Path $exe)) { throw 'target\release\StreamingGames.exe not found; run .\build.ps1 first' }

$stage = Join-Path $env:TEMP "streaminggames-release-$version"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory "$stage\StreamingGames" | Out-Null
Copy-Item $exe "$stage\StreamingGames\StreamingGames.exe"
Copy-Item "$PSScriptRoot\lists" "$stage\StreamingGames\lists" -Recurse
Copy-Item "$PSScriptRoot\extension" "$stage\StreamingGames\extension" -Recurse
Copy-Item "$PSScriptRoot\assets\help.html", "$PSScriptRoot\assets\README.txt", "$PSScriptRoot\CREDITS.txt" "$stage\StreamingGames"

New-Item -ItemType Directory -Force "$PSScriptRoot\release" | Out-Null
$zip = "$PSScriptRoot\release\StreamingGames-v$version.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path "$stage\StreamingGames" -DestinationPath $zip
Remove-Item -Recurse -Force $stage
Write-Host "Created release\StreamingGames-v$version.zip"
