param(
    [string]$Version = "latest",
    [string]$InstallDir = (Join-Path $env:USERPROFILE ".local\bin"),
    [switch]$SkipDockerShim
)

$ErrorActionPreference = "Stop"
$Repo = "seven0070/strix-suite"

New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null

$BaseUrl = if ($Version -eq "latest") {
    "https://github.com/$Repo/releases/latest/download"
} else {
    "https://github.com/$Repo/releases/download/$Version"
}

$Assets = @("strix-browser.exe", "strix-box.exe", "strix-ctl.exe", "strix-claude.exe")

Write-Host "[strix-suite] Installing prebuilt binaries to $InstallDir ..." -ForegroundColor Cyan
foreach ($bin in $Assets) {
    $url = "$BaseUrl/$bin"
    $out = Join-Path $InstallDir $bin
    Write-Host "  -> Downloading $bin" -ForegroundColor Gray
    Invoke-WebRequest -Uri $url -OutFile $out -UseBasicParsing
}

if (-not $SkipDockerShim) {
    Copy-Item (Join-Path $InstallDir "strix-box.exe") (Join-Path $InstallDir "docker.exe") -Force
    Write-Host "  -> Installed docker.exe shim -> strix-box.exe" -ForegroundColor Gray
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$InstallDir*") {
    $NewPath = if ([string]::IsNullOrWhiteSpace($UserPath)) { $InstallDir } else { "$InstallDir;$UserPath" }
    [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
    $env:Path = "$InstallDir;$env:Path"
    Write-Host "[strix-suite] Added $InstallDir to User PATH." -ForegroundColor Green
}

Write-Host "[strix-suite] Done! Available commands: strix-browser, strix-box, strix-ctl, strix-claude" -ForegroundColor Green
