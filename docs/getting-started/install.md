# Install

ACD ships for **Windows 10 and 11 (64-bit)**. It is written in Rust and the optimizer's Python
runtime is bundled, so nothing else needs installing. Other platforms are not supported yet;
the engine is portable, and you can build the CLI from source on Linux or macOS, but the desktop
app and the bundled Python runtime are only built and tested for Windows.

## Download the release

1. Open the [Releases page](https://github.com/BennyGodwinM/Constraint-Optimization/releases) on
   GitHub and download the newest `acd-<version>-windows-x64.zip` (for example `acd-v0.1.0-windows-x64.zip`).
2. Unzip it anywhere you can write to, for example `C:\Tools\acd`.
3. The folder contains:

   | File or folder | Purpose |
   |---|---|
   | `acd.exe` | Command-line solver ([reference](../reference/cli.md)) |
   | `acd-ui.exe` | Desktop app |
   | `acd-mdo.exe` | Command-line bridge to the OpenMDAO optimizer |
   | `runtime\` | Bundled embeddable Python with OpenMDAO, SciPy and NumPy |
   | `engine\` | The `acd_mdo` Python package that `acd-mdo.exe` runs |
   | `examples\` | Sample projects used throughout this guide |

4. Optionally add the folder to your `PATH` so you can type `acd` anywhere:

   ```powershell
   setx PATH "$env:PATH;C:\Tools\acd"
   ```

Releases are built by GitHub Actions when a `v*` tag is pushed, so each one is reproducible from
the tagged source.

:::{tip}
Windows SmartScreen may warn about an unsigned `.exe` the first time you run it. Choose *More
info* then *Run anyway*. Code signing is on the roadmap; until then you can verify a download by
building from source.
:::

## Check the install

```powershell
acd --version
acd-mdo engine
```

`acd-mdo engine` prints which Python it found and the versions of OpenMDAO, SciPy and NumPy:

```{literalinclude} /_generated/engine.txt
:language: json
```

## Build from source

You need [Rust](https://rustup.rs) (stable, 1.80 or newer) and, for the optimizer, Python 3.10 or
newer.

```powershell
git clone https://github.com/BennyGodwinM/Constraint-Optimization
cd Constraint-Optimization
cargo build --release -p acd -p acd-ui -p acd-mdo
pip install -r python/requirements.txt     # only needed for acd-mdo
```

The binaries appear in `target\release\`. To produce the same bundled Python runtime that the
release uses, run `python\bundle_windows.ps1`.

```{admonition} How acd-mdo finds Python
:class: tip
`acd-mdo` looks for an interpreter in this order: `--python`, the `ACD_PYTHON` environment
variable, `runtime\python.exe` next to the executable, then `python3` or `python` on `PATH`. The
engine package is found from `--engine`, `ACD_MDO_ENGINE`, `engine\` next to the executable, then
the `python\` folder of a source checkout.
```

## Uninstall

Delete the folder. ACD writes nothing to the registry, and it only writes files where you ask
it to (`--out`, or the **Write reports** button on the Reports tab, which writes to the folder you choose). The app stores its theme choice and your saved presets in an `acd` folder under `%APPDATA%`.

## Updating

The app checks GitHub Releases once at start-up. When a newer version exists, a blue **Update to vX.Y.Z** button appears in the top bar; one click downloads the zip, verifies its SHA-256 against the release's `SHA256SUMS.txt`, replaces the files in place and offers **Restart**. Nothing is installed without a matching checksum, and an offline machine just shows nothing.

From the command line, `acd update --check` reports whether a newer release exists, `acd update` installs it, and `acd update --msi` downloads the verified MSI and starts the Windows installer (use this when the app lives in a protected folder such as Program Files). Set `ACD_NO_UPDATE_CHECK=1` to switch the start-up check off.
