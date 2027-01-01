# End-to-end test of the in-app updater on Windows, with no real release involved.
#   * builds the current code as version N and again as version 9.9.9 (N+1),
#   * serves a fake GitHub-style release feed for 9.9.9 from a local web server (ACD_UPDATE_FEED),
#   * installs N as a portable copy, then updates it through the real code path
#     (download, SHA-256 check, helper script, replace files, relaunch) and checks that
#     the files really are 9.9.9 afterwards.
# Scenarios: A) CLI `acd update --install` on a portable (zip) copy; B) a feed with a wrong checksum,
# which must be refused and leave the install untouched; C) MSI to MSI through the GUI: install the
# N MSI, let the app (running on Mesa software OpenGL, since hosted runners have no GPU) find, download,
# verify and apply the 9.9.9 MSI, relaunch, and show the what's-new card.
param([string]$Work = (Join-Path $env:RUNNER_TEMP "upd"))
$ErrorActionPreference = "Stop"
$new = "9.9.9"
$repo = (Get-Location).Path
New-Item -ItemType Directory -Force $Work | Out-Null

function Stage($dir) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item target/release/acd.exe, target/release/acd-ui.exe $dir
    Copy-Item LICENSE, README.md $dir
}

# 1. Build N, then N+1 (the workspace version is bumped for the second build only).
cargo build --release -p acd -p acd-ui
if ($LASTEXITCODE) { throw "build N failed" }
$cur = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
Stage "$Work\N"
(Get-Content Cargo.toml -Raw) -replace '(?m)^version\s*=\s*"[^"]+"', "version = `"$new`"" | Set-Content Cargo.toml -NoNewline
cargo build --release -p acd -p acd-ui
if ($LASTEXITCODE) { throw "build N+1 failed" }
Stage "$Work\N1"
& "$Work\N\acd.exe" --version
& "$Work\N1\acd.exe" --version
if ((& "$Work\N\acd.exe" --version) -notmatch [regex]::Escape($cur)) { throw "N is not $cur" }
if ((& "$Work\N1\acd.exe" --version) -notmatch [regex]::Escape($new)) { throw "N+1 is not $new" }

# 1b. MSIs for N and N+1 from a minimal staging folder (placeholders stand in for the large bundled
# runtime and tools; the installer layout is the real one).
function Stage-Msi($src, $dest) {
    New-Item -ItemType Directory -Force $dest | Out-Null
    Copy-Item "$src\*" $dest -Recurse
    foreach ($d in "examples", "runtime", "engine", "tools\su2", "tools\gmsh", "tools\avl", "tools\xfoil") {
        New-Item -ItemType Directory -Force "$dest\$d" | Out-Null
        "placeholder" | Set-Content "$dest\$d\placeholder.txt"
    }
    "notice" | Set-Content "$dest\tools\THIRD-PARTY-NOTICES.txt"
    "notice" | Set-Content "$dest\tools\THIRD-PARTY-AVL-XFOIL.txt"
}
dotnet tool install --global wix --version 5.0.2
wix extension add -g WixToolset.UI.wixext/5.0.2
Stage-Msi "$Work\N" "$Work\msiN"
Stage-Msi "$Work\N1" "$Work\msiN1"
./packaging/windows/build-msi.ps1 -Source "$Work\msiN" -Version $cur -Out "$Work\acd-N.msi"
./packaging/windows/build-msi.ps1 -Source "$Work\msiN1" -Version $new -Out "$Work\acd-N1.msi"

# 2. The fake release feed (good and with a wrong checksum).
function Make-Feed($dir, $port, $badSums) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    $name = "acd-v$new-windows-x64.zip"
    Compress-Archive -Path "$Work\N1\*" -DestinationPath "$dir\$name" -Force
    $hash = (Get-FileHash "$dir\$name" -Algorithm SHA256).Hash.ToLower()
    if ($badSums) { $hash = "0" * 64 }
    $msiName = "acd-v$new-windows-x64.msi"
    Copy-Item "$Work\acd-N1.msi" "$dir\$msiName"
    $msiHash = (Get-FileHash "$dir\$msiName" -Algorithm SHA256).Hash.ToLower()
    if ($badSums) { $msiHash = "0" * 64 }
    @("$hash  $name", "$msiHash  $msiName") | Set-Content "$dir\SHA256SUMS.txt" -Encoding ascii
    $base = "http://127.0.0.1:$port"
    $body = "v$new is the update end-to-end test release.`n`n### Added`n- A fake feature that proves the what's new card.`n`n### Fixed`n- A fake fix.`n"
    $rel = @(@{
        tag_name = "v$new"; name = "v$new"; body = $body; draft = $false; prerelease = $false
        published_at = "2027-01-01T00:00:00Z"; html_url = "$base/notes"
        assets = @(
            @{ name = $name; browser_download_url = "$base/$name"; size = (Get-Item "$dir\$name").Length },
            @{ name = $msiName; browser_download_url = "$base/$msiName"; size = (Get-Item "$dir\$msiName").Length },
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
    while ((Get-Date) -lt $end) {
        # While the updater swaps acd.exe, starting it fails ("being used by another process"): try again.
        try { if (& $test) { return } } catch { Write-Host "waiting ($what): $_" }
        Start-Sleep 1
    }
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

# 3C. MSI to MSI through the GUI, with Mesa software OpenGL beside the installed exe.
Write-Host "== C: MSI to MSI through the GUI =="
$mesa = Join-Path $Work "mesa"
New-Item -ItemType Directory -Force $mesa | Out-Null
gh release download -R pal1000/mesa-dist-win -p "mesa3d-*-release-msvc.7z" -D $mesa
if ($LASTEXITCODE) { throw "could not download Mesa" }
7z x -y -o"$mesa\x" (Get-ChildItem $mesa -Filter *.7z | Select-Object -First 1).FullName | Out-Null
$p = Start-Process msiexec -ArgumentList "/i `"$Work\acd-N.msi`" /qn /l*v `"$Work\install-N.log`"" -Wait -PassThru
if ($p.ExitCode -ne 0) { Get-Content "$Work\install-N.log" -Tail 40; throw "C: install of N failed: $($p.ExitCode)" }
$inst = "$env:ProgramFiles\AVIDES"
if ((Version-Of $inst) -notmatch [regex]::Escape($cur)) { throw "C: installed N is not $cur" }
Copy-Item "$mesa\x\x64\*.dll" $inst
Env-For $good "$Work\C.log" "$Work\C-appdata"
$env:ACD_UPDATE_AUTO = "1"
$env:GALLIUM_DRIVER = "llvmpipe"
$ui = Start-Process "$inst\acd-ui.exe" -PassThru -RedirectStandardError "$Work\C.err" -RedirectStandardOutput "$Work\C.out"
try {
    Wait-For "C: GUI started" 90 { (Test-Path "$Work\C.log") -and ((Get-Content "$Work\C.log" -Raw) -match "started $([regex]::Escape($cur))") }
    Wait-For "C: found, verified, applying" 180 { (Get-Content "$Work\C.log" -Raw) -match "applying" }
    Wait-For "C: relaunched as $new with the what's-new card" 240 { (Get-Content "$Work\C.log" -Raw) -match "whats_new v$([regex]::Escape($new))" }
} finally {
    Write-Host "-- C events --"; Get-Content "$Work\C.log" -ErrorAction SilentlyContinue | Write-Host
    Write-Host "-- C stderr --"; Get-Content "$Work\C.err" -ErrorAction SilentlyContinue | Select-Object -First 30 | Write-Host
    Stop-Process -Name acd-ui -Force -ErrorAction SilentlyContinue
}
$log = Get-Content "$Work\C.log" -Raw
if ($log -notmatch "found v$new") { throw "C: no 'found' event" }
if ($log -notmatch "started $([regex]::Escape($new))") { throw "C: relaunched app did not report $new" }
if ((Version-Of $inst) -notmatch [regex]::Escape($new)) { throw "C: installed files are not $new" }
# The old version was replaced, not installed beside: exactly one AVIDES product.
$products = @(Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*" | Where-Object { $_.DisplayName -eq "AVIDES" })
if ($products.Count -ne 1 -or $products[0].DisplayVersion -ne $new) { throw "C: expected one AVIDES product at $new, found $($products.Count)" }
Remove-Item Env:ACD_UPDATE_AUTO; Remove-Item Env:GALLIUM_DRIVER
Write-Host "C ok"
Get-Process python -ErrorAction SilentlyContinue | Stop-Process -Force
Write-Host "update end-to-end: all scenarios passed"
