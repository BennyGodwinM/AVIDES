# Bundle a private Python runtime with OpenMDAO next to the acd executables, so the OpenMDAO
# optimizer works on a machine without Python. Produces <Dest>\runtime\python.exe and
# <Dest>\engine\acd_mdo, which is where acd-mdo looks for them.
#
#   pwsh python/bundle_windows.ps1 -Dest dist/acd
#
# Uses the official embeddable CPython zip and installs the engine requirements into it.
param(
    [Parameter(Mandatory = $true)][string]$Dest,
    [string]$PythonVersion = "3.12.8"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$py = Join-Path $Dest "runtime"
New-Item -ItemType Directory -Force $py | Out-Null

$zip = Join-Path $env:RUNNER_TEMP "python-embed.zip"
if (-not $env:RUNNER_TEMP) { $zip = Join-Path ([IO.Path]::GetTempPath()) "python-embed.zip" }
Invoke-WebRequest "https://www.python.org/ftp/python/$PythonVersion/python-$PythonVersion-embed-amd64.zip" -OutFile $zip
Expand-Archive $zip -DestinationPath $py -Force

# The embeddable build ignores site-packages unless `import site` is enabled in its ._pth file.
$pth = Get-ChildItem $py -Filter "python*._pth" | Select-Object -First 1
(Get-Content $pth.FullName) -replace '^#\s*import site', 'import site' | Set-Content $pth.FullName
Add-Content $pth.FullName "Lib\site-packages"
# The embeddable build ignores PYTHONPATH when a ._pth file exists, so list the engine folder
# (shipped next to runtime/) explicitly; paths in a ._pth file are relative to that file.
Add-Content $pth.FullName "..\engine"

# Install the requirements with the build machine's pip into the bundled site-packages.
$site = Join-Path $py "Lib\site-packages"
New-Item -ItemType Directory -Force $site | Out-Null
python -m pip install --disable-pip-version-check --no-warn-script-location --only-binary=:all: `
    --python-version ($PythonVersion -replace '^(\d+)\.(\d+).*', '$1$2') --platform win_amd64 `
    --target $site -r (Join-Path $root "python\requirements.txt") -r (Join-Path $root "python\requirements-analysis.txt")

# pyCycle (om-pycycle) is pure Python and not on PyPI: install the pinned source archive without its dependencies.
python -m pip install --disable-pip-version-check --no-warn-script-location --no-deps --target $site https://github.com/OpenMDAO/pyCycle/archive/ee7e16126a7a54b5fe35292c53b7eb4e9572620b.zip
if ($LASTEXITCODE -ne 0) { throw "could not install om-pycycle" }

# Ship the engine package itself.
$eng = Join-Path $Dest "engine"
New-Item -ItemType Directory -Force $eng | Out-Null
Copy-Item -Recurse -Force (Join-Path $root "python\acd_mdo") $eng
Get-ChildItem $eng -Recurse -Directory -Filter "__pycache__" | Remove-Item -Recurse -Force

# Smoke test: the bundled interpreter must import the engine and OpenMDAO.
$env:PYTHONPATH = $null
& (Join-Path $py "python.exe") -m acd_mdo --version
if ($LASTEXITCODE -ne 0) { throw "bundled Python could not run the engine" }

# Tidy the bundle: no stray (possibly empty) wheel files and no compiled-bytecode caches.
Get-ChildItem $py -Recurse -File -Filter "*.whl" | Remove-Item -Force
Get-ChildItem $Dest -Recurse -Directory -Filter "__pycache__" | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
