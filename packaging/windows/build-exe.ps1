# Build the setup .exe installer (Inno Setup 6) from a staged dist\acd folder.
#   pwsh packaging/windows/build-exe.ps1 -Source dist/acd -Version 1.0.1 -Out acd-v1.0.1-windows-x64-setup.exe
# Needs Inno Setup 6 (choco install innosetup).
param(
    [Parameter(Mandatory = $true)][string]$Source,
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$Source = (Resolve-Path $Source).Path
$num = ($Version -replace '^v', '') -replace '[-+].*$', ''
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (-not (Test-Path $iscc)) { $iscc = "$env:ProgramFiles\Inno Setup 6\ISCC.exe" }
$outFull = Join-Path (Get-Location) $Out
$outDir = Split-Path $outFull
$outName = [IO.Path]::GetFileNameWithoutExtension($outFull)
& $iscc "/DVersion=$num" "/DSource=$Source" "/DIcon=$(Join-Path $here 'acd.ico')" "/DOutDir=$outDir" "/DOutName=$outName" (Join-Path $here "acd.iss")
if ($LASTEXITCODE -ne 0) { throw "iscc failed" }
Write-Host "Built $outFull"
