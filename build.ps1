# Builds StreamingGames.exe. Every build raises the last number of the version
# (1.1.1 -> 1.1.2) in Cargo.toml; the program shows it in the bottom-right corner.
# Usage:  .\build.ps1
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$toml = [IO.File]::ReadAllText("$PSScriptRoot\Cargo.toml")
$rx = [regex]'(?m)^version\s*=\s*"(\d+)\.(\d+)\.(\d+)"'
$m = $rx.Match($toml)
if (-not $m.Success) { throw 'No version line found in Cargo.toml' }
$old = "$($m.Groups[1].Value).$($m.Groups[2].Value).$($m.Groups[3].Value)"
$new = "$($m.Groups[1].Value).$($m.Groups[2].Value).$([int]$m.Groups[3].Value + 1)"
$utf8 = New-Object Text.UTF8Encoding $false
[IO.File]::WriteAllText("$PSScriptRoot\Cargo.toml", $rx.Replace($toml, "version = `"$new`"", 1), $utf8)
Write-Host "Version $old -> $new"

# cargo prints progress on stderr; don't let that count as an error.
$ErrorActionPreference = 'Continue'
cargo build --release 2>&1 | ForEach-Object { "$_" }
$ErrorActionPreference = 'Stop'
if ($LASTEXITCODE -ne 0) {
    # Put the old number back so a failed build doesn't use up a version.
    [IO.File]::WriteAllText("$PSScriptRoot\Cargo.toml", $toml, $utf8)
    throw "Build failed; version stays $old"
}

if (Get-Process StreamingGames -ErrorAction SilentlyContinue) {
    Write-Host "Built v$new, but Streaming Games is open: close it and run this again to install."
} else {
    Copy-Item "$PSScriptRoot\target\release\StreamingGames.exe" "$PSScriptRoot\StreamingGames.exe" -Force
    Write-Host "Installed StreamingGames.exe  v$new"
}
