# Packaging

`.github/workflows/release.yml` builds, on every `v*` tag (and on manual runs and packaging PRs):

- `acd-<tag>-windows-x64.msi`: installer (WiX v5). Per-machine, installs to `Program Files\AVIDES`.
  Optional features: bundled Python/OpenMDAO engine, Start menu shortcuts, `acd` on PATH. Newer versions upgrade in place; downgrades are refused.
  Silent install: `msiexec /i acd-...msi /qn`; without PATH: `ADDLOCAL=Main,Engine,StartMenu`.
- `acd-<tag>-windows-x64.zip`: portable build, same contents.
- `SHA256SUMS.txt`.

The workflow install-tests the MSI on the runner (install, run `acd` from PATH, engine check, reinstall, uninstall).

## Code signing (optional)

Signing is skipped unless repository secrets are set. To enable it, add:

- `WINDOWS_CERT_PFX_BASE64`: base64 of the code-signing `.pfx` (`[Convert]::ToBase64String([IO.File]::ReadAllBytes("cert.pfx"))`)
- `WINDOWS_CERT_PASSWORD`: its password
- `WINDOWS_CERT_TIMESTAMP`: optional timestamp URL (default DigiCert)

Without a certificate Windows SmartScreen will warn on first run; the app is otherwise unaffected.
