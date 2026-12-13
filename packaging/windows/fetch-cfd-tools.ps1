# Download SU2 and Gmsh (separate programs, run by the app as external executables) and stage them
# under <Dest>\tools\su2 and <Dest>\tools\gmsh so the zip and the MSI ship them.
#
#   pwsh packaging/windows/fetch-cfd-tools.ps1 -Dest dist/acd
#
# Versions come from cfd-tools.json; both programs are pinned by version and SHA-256 (use tag
# "latest" and sha256 null to try a newer SU2). The hashes are written to
# tools\THIRD-PARTY-NOTICES.txt so a release records exactly what it shipped.
param([Parameter(Mandatory = $true)][string]$Dest)
$ErrorActionPreference = "Stop"
$cfg = Get-Content (Join-Path $PSScriptRoot "cfd-tools.json") -Raw | ConvertFrom-Json
$Dest = (Resolve-Path $Dest).Path
$tools = Join-Path $Dest "tools"
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("acd-cfd-" + [Guid]::NewGuid())
New-Item -ItemType Directory $tools, $tmp -Force | Out-Null

function Get-Verified([string]$Url, [string]$Out, $Sha) {
    Invoke-WebRequest -Uri $Url -OutFile $Out -UseBasicParsing
    $h = (Get-FileHash $Out -Algorithm SHA256).Hash.ToLower()
    if ($Sha -and $h -ne $Sha.ToLower()) { throw "SHA-256 mismatch for $Url`: expected $Sha, got $h" }
    return $h
}

function Stage-Exe([string]$Zip, [string]$ExeName, [string]$Target) {
    $x = Join-Path $tmp ([IO.Path]::GetFileNameWithoutExtension($Zip))
    Expand-Archive $Zip -DestinationPath $x -Force
    $exe = Get-ChildItem $x -Recurse -Filter $ExeName | Select-Object -First 1
    if (-not $exe) { throw "$ExeName not found inside $Zip" }
    New-Item -ItemType Directory $Target -Force | Out-Null
    Copy-Item (Join-Path $exe.DirectoryName "*") $Target -Recurse -Force
    # licence and credits files that sit next to or above the executable
    foreach ($n in "LICENSE*", "COPYING*", "CREDITS*") {
        Get-ChildItem $x -Recurse -Filter $n -File | Select-Object -First 1 |
            ForEach-Object { Copy-Item $_.FullName (Join-Path $Target $_.Name) -Force }
    }
}

# --- Gmsh (GPL, single static executable)
$g = $cfg.gmsh
$gzip = Join-Path $tmp "gmsh.zip"
$ghash = Get-Verified $g.url $gzip $g.sha256
Stage-Exe $gzip "gmsh.exe" (Join-Path $tools "gmsh")

# --- SU2 (LGPL-2.1, OpenMP build: no MPI runtime needed)
# A pinned tag is fetched by its conventional file name first (no API call, so a shared rate limit
# cannot break a release); the release API is the fallback and the only route for "latest".
$s = $cfg.su2
$szip = Join-Path $tmp "su2.zip"
$shash = $null; $relTag = $s.tag; $url = $null
if ($s.tag -ne "latest") {
    $url = "https://github.com/$($s.repo)/releases/download/$($s.tag)/SU2-$($s.tag)-$($s.asset_suffix)"
    try { $shash = Get-Verified $url $szip $s.sha256 } catch { Write-Host "direct SU2 download failed ($($_.Exception.Message)); using the release API"; $shash = $null }
}
if (-not $shash) {
    $api = "https://api.github.com/repos/$($s.repo)/releases/" + $(if ($s.tag -eq "latest") { "latest" } else { "tags/$($s.tag)" })
    $hdr = @{ "User-Agent" = "acd-release"; "Accept" = "application/vnd.github+json" }
    if ($env:GITHUB_TOKEN) { $hdr["Authorization"] = "Bearer $env:GITHUB_TOKEN" }
    $rel = $null
    foreach ($try in 1..4) {
        try { $rel = Invoke-RestMethod -Uri $api -Headers $hdr; break }
        catch { if ($try -eq 4) { throw }; Start-Sleep -Seconds (20 * $try) }
    }
    $asset = $rel.assets | Where-Object { $_.name -like "*$($s.asset_suffix)" } | Select-Object -First 1
    if (-not $asset) { throw "no asset ending in $($s.asset_suffix) in $($rel.tag_name)" }
    $url = $asset.browser_download_url; $relTag = $rel.tag_name
    $shash = Get-Verified $url $szip $s.sha256
}
Stage-Exe $szip "SU2_CFD.exe" (Join-Path $tools "su2")

@"
Third-party programs shipped in this folder
===========================================
The app runs these as separate executables; it does not link against them, and it is MIT
licensed independently of them.

Gmsh $($g.version)  (GPL-2.0-or-later with linking exception)  https://gmsh.info/
  source: https://gitlab.onelab.info/gmsh/gmsh   archive: $($g.url)
  SHA-256 $ghash

SU2 $relTag  (LGPL-2.1)  https://su2code.github.io/
  source: https://github.com/su2code/SU2/releases/tag/$relTag   archive: $url
  SHA-256 $shash

Each program's own licence and credits files are kept next to its executable. To replace a
bundled program, set its path under [tools.su2] / helper_path in the project file; a
program on PATH is preferred over the bundled one.
"@ | Set-Content (Join-Path $tools "THIRD-PARTY-NOTICES.txt") -Encoding utf8
Write-Host "Gmsh $($g.version) sha256 $ghash"
Write-Host "SU2 $relTag sha256 $shash"
Remove-Item $tmp -Recurse -Force
