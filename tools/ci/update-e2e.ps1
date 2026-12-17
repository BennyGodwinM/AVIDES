# End-to-end test of the in-app updater on Windows, with no real release involved.
#   * builds the current code as version N and again as version 9.9.9 (N+1),
#   * serves a fake GitHub-style release feed for 9.9.9 from a local web server (ACD_UPDATE_FEED),
#   * installs N as a portable copy, then updates it through the real code path
#     (download, SHA-256 check, helper script, replace files, relaunch) and checks that
#     the files really are 9.9.9 afterwards.
# Scenarios: A) CLI `acd update --install`; B) a feed with a wrong checksum, which must be
# refused and leave the install untouched.
param([string]$Work = (Join-Path $env:RUNNER_TEMP "upd"))
$ErrorActionPreference = "Stop"
$new = "9.9.9"
$repo = (Get-Location).Path
New-Item -ItemType Directory -Force $Work | Out-Null

function Stage($dir) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item target/release/acd.exe $dir
    Copy-Item LICENSE, README.md $dir
}

# 1. Build N, then N+1 (the workspace version is bumped for the second build only).
cargo build --release -p acd
if ($LASTEXITCODE) { throw "build N failed" }
$cur = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
Stage "$Work\N"
(Get-Content Cargo.toml -Raw) -replace '(?m)^version\s*=\s*"[^"]+"', "version = `"$new`"" | Set-Content Cargo.toml -NoNewline
cargo build --release -p acd
if ($LASTEXITCODE) { throw "build N+1 failed" }
Stage "$Work\N1"
& "$Work\N\acd.exe" --version
& "$Work\N1\acd.exe" --version
if ((& "$Work\N\acd.exe" --version) -notmatch [regex]::Escape($cur)) { throw "N is not $cur" }
if ((& "$Work\N1\acd.exe" --version) -notmatch [regex]::Escape($new)) { throw "N+1 is not $new" }

# 2. The fake release feed (good and with a wrong checksum).
function Make-Feed($dir, $port, $badSums) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    $name = "acd-v$new-windows-x64.zip"
    Compress-Archive -Path "$Work\N1\*" -DestinationPath "$dir\$name" -Force
    $hash = (Get-FileHash "$dir\$name" -Algorithm SHA256).Hash.ToLower()
    if ($badSums) { $hash = "0" * 64 }
    "$hash  $name" | Set-Content "$dir\SHA256SUMS.txt" -Encoding ascii
    $base = "http://127.0.0.1:$port"
    $body = "v$new is the update end-to-end test release.`n`n### Added`n- A fake feature that proves the what's new card.`n`n### Fixed`n- A fake fix.`n"
    $rel = @(@{
        tag_name = "v$new"; name = "v$new"; body = $body; draft = $false; prerelease = $false
        published_at = "2027-01-01T00:00:00Z"; html_url = "$base/notes"
        assets = @(
            @{ name = $name; browser_download_url = "$base/$name"; size = (Get-Item "$dir\$name").Length },
            @{ name = "SHA256SUMS.txt"; browser_download_url = "$base/SHA256SUMS.txt"; size = 100 }
        )
    })
    ConvertTo-Json -InputObject $rel -Depth 6 | Set-Content "$dir\releases" -Encoding ascii
    Start-Process python -ArgumentList "-m", "http.server", $port, "--bind", "127.0.0.1", "--directory", $dir -WindowStyle Hidden
    for ($i = 0; $i -lt 30; $i++) {
        try { Invoke-WebRequest "$base/releases" -UseBasicParsing | Out-Null; return $base } catch { Start-Sleep 1 }
    }
    throw "feed on port $port did not start"
}
$good = Make-Feed "$Work\feed-good" 8765 $false
$bad = Make-Feed "$Work\feed-bad" 8766 $true

function Version-Of($dir) { (& "$dir\acd.exe" --version | Out-String).Trim() }
function Wait-For($what, $timeout, [scriptblock]$test) {
    $end = (Get-Date).AddSeconds($timeout)
    while ((Get-Date) -lt $end) { if (& $test) { return }; Start-Sleep 1 }
    throw "timed out waiting for: $what"
}
function Env-For($feed, $log, $appdata) {
    $env:ACD_UPDATE_FEED = $feed; $env:ACD_UPDATE_LOG = $log; $env:APPDATA = $appdata
    New-Item -ItemType Directory -Force $appdata | Out-Null
}

# 3A. CLI update, real install path.
Write-Host "== A: CLI update =="
Copy-Item "$Work\N" "$Work\A" -Recurse
Env-For $good "$Work\A.log" "$Work\A-appdata"
$out = & "$Work\A\acd.exe" update | Out-String
Write-Host $out
if ($out -notmatch "v$new") { throw "A: update not offered" }
if ($out -notmatch "update end-to-end test release") { throw "A: notes not shown" }
& "$Work\A\acd.exe" update --install
if ($LASTEXITCODE) { throw "A: update --install failed" }
Wait-For "A: files replaced by $new" 120 { (Version-Of "$Work\A") -match [regex]::Escape($new) }
Write-Host "A ok: $(Version-Of "$Work\A")"
Get-Content "$Work\A.log" | Write-Host

# (The GUI half of the update, auto-accept and the what's-new card, is covered by update-e2e-gui.sh on
# Linux: hosted Windows runners have no OpenGL 2.0 for the egui window.)

# 3B. A tampered package (checksum mismatch) must be refused and nothing replaced.
Write-Host "== B: wrong checksum =="
Copy-Item "$Work\N" "$Work\B" -Recurse
Env-For $bad "$Work\B.log" "$Work\B-appdata"
$out = & "$Work\B\acd.exe" update --install 2>&1 | Out-String
Write-Host $out
if ($LASTEXITCODE -eq 0) { throw "B: update with a wrong checksum succeeded" }
if ($out -notmatch "checksum mismatch") { throw "B: no checksum error" }
Start-Sleep 5
if ((Version-Of "$Work\B") -notmatch [regex]::Escape($cur)) { throw "B: install was modified" }
Write-Host "B ok"
Get-Process python -ErrorAction SilentlyContinue | Stop-Process -Force
Write-Host "update end-to-end: all scenarios passed"
