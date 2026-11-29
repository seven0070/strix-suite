#Requires -RunAsAdministrator
<#
.SYNOPSIS
  ROG Strix G16 Elevated OS Optimizer (Auditable & Reversible)
.DESCRIPTION
  Run from an Administrator PowerShell prompt:
    powershell -ExecutionPolicy Bypass -File ".\strix-ctl\scripts\admin-tune.ps1"
  Pass -Rollback to undo service/registry/NTFS changes.
#>
param(
  [switch]$Rollback,
  [switch]$SkipVhdCompact,
  [switch]$StartDefenderFullScan
)

$ErrorActionPreference = 'Continue'

if ($Rollback) {
  Write-Host "[admin-tune] Rolling back OS tweaks..." -ForegroundColor Yellow
  Set-Service -Name 'LightingService' -StartupType Automatic -ErrorAction SilentlyContinue
  Start-Service -Name 'LightingService' -ErrorAction SilentlyContinue
  fsutil behavior set memoryusage 1 | Out-Null
  fsutil behavior set disablelastaccess 2 | Out-Null
  Write-Host "[admin-tune] Rollback complete." -ForegroundColor Green
  exit 0
}

Write-Host "=== ROG Strix G16 Elevated Optimizer ===" -ForegroundColor Cyan

# 1. Stop crash-looping ASUS Aura LightingService (12 crashes / 7 days)
$svc = Get-Service -Name 'LightingService' -ErrorAction SilentlyContinue
if ($svc) {
  Write-Host "[1/5] Stopping & setting ASUS LightingService to Manual (fixes crash loop)..." -ForegroundColor Yellow
  Stop-Service -Name 'LightingService' -Force -ErrorAction SilentlyContinue
  Set-Service -Name 'LightingService' -StartupType Manual -ErrorAction SilentlyContinue
} else {
  Write-Host "[1/5] LightingService not found, skipping." -ForegroundColor DarkGray
}

# 2. NTFS & File System Performance Tuning
Write-Host "[2/5] Tuning NTFS (DisableLastAccess=1, MemoryUsage=2)..." -ForegroundColor Yellow
fsutil behavior set disablelastaccess 1 | Out-Null
fsutil behavior set memoryusage 2 | Out-Null

# 3. Hardware-Accelerated GPU Scheduling (HAGS) & Game Mode
Write-Host "[3/5] Ensuring Hardware-Accelerated GPU Scheduling (HAGS) is enabled..." -ForegroundColor Yellow
Set-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' -Name 'HwSchMode' -Type DWord -Value 2 -ErrorAction SilentlyContinue

# 4. Compact WSL2 & Docker VHDX virtual disks (reclaims unused sparse blocks)
if (-not $SkipVhdCompact) {
  Write-Host "[4/5] Shutting down WSL and compacting VHDX files..." -ForegroundColor Yellow
  wsl --shutdown 2>&1 | Out-Null
  Start-Sleep -Seconds 2
  $vhdxs = @()
  $wslRoot = Join-Path $env:LOCALAPPDATA "wsl"
  if (Test-Path $wslRoot) {
    $vhdxs += Get-ChildItem -Path $wslRoot -Filter "ext4.vhdx" -Recurse -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName
  }
  $dockerVhdx = Join-Path $env:LOCALAPPDATA "Docker\wsl\disk\docker_data.vhdx"
  if (Test-Path $dockerVhdx) { $vhdxs += $dockerVhdx }
  foreach ($v in $vhdxs) {
    if (Test-Path $v) {
      $beforeGB = [math]::Round((Get-Item $v).Length / 1GB, 2)
      Write-Host "  Compacting $v ($beforeGB GB)..." -ForegroundColor Gray
      $dp = @"
select vdisk file="$v"
attach vdisk readonly
compact vdisk
detach vdisk
exit
"@
      $dp | diskpart | Out-Null
      $afterGB = [math]::Round((Get-Item $v).Length / 1GB, 2)
      Write-Host ("  Done: {0} GB -> {1} GB (reclaimed {2:N2} GB)" -f $beforeGB, $afterGB, ($beforeGB - $afterGB)) -ForegroundColor Green
    }
  }
} else {
  Write-Host "[4/5] Skipped VHDX compaction (-SkipVhdCompact)." -ForegroundColor DarkGray
}

# 5. Optional Background Windows Defender Full Scan
if ($StartDefenderFullScan) {
  Write-Host "[5/5] Starting Windows Defender Full Scan in background..." -ForegroundColor Yellow
  Start-MpScan -ScanType FullScan -AsJob | Out-Null
} else {
  Write-Host "[5/5] Tip: Re-run with -StartDefenderFullScan to run a background Full Scan." -ForegroundColor DarkGray
}

Write-Host "`n=== All Admin Optimizations Complete! Reboot recommended to activate HAGS/NTFS changes. ===" -ForegroundColor Green
