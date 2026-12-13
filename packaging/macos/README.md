# macOS packaging: external tools

`bundle-tools.sh <dest> <arch>` downloads SU2 and Gmsh into `<dest>/tools/`, checks their SHA-256 and runs
`SU2_CFD --help` and `gmsh --version`. Use `<dest>` = `Aircraft Constraint Designer.app/Contents/Resources`;
the app finds `Resources/tools/{su2,gmsh}/bin` relative to its executable (`acd-tools` `tool::path_dirs`).

Sources (asset names checked against the release downloads):
- SU2 (LGPL-2.1): `su2code/SU2` release `SU2-v8.5.0-macos64.zip` (zip holding `macos64.zip` holding `bin/`). Upstream ships
  x86_64 only, linked against system libs only; it runs on Apple silicon under Rosetta 2. v8.6.0 has no macOS asset, so the
  version is pinned (`SU2_VERSION`, `SU2_SHA256`).
- Gmsh (GPL-2.0+): `https://gmsh.info/bin/macOS/gmsh-4.15.2-{MacOSARM,MacOSX}-sdk.tgz` (native arm64 exists, so no pip/Homebrew
  fallback). Only `bin/gmsh` and `lib/libgmsh*.dylib` are kept. Licence notes are written next to each tool.

Release job step (macOS runner, after the app bundle exists; `$APP` is the `.app` path, `$ARCH` is `arm64` or `x86_64`):

```yaml
      - name: Bundle SU2 and Gmsh
        run: bash packaging/macos/bundle-tools.sh "$APP/Contents/Resources" "$ARCH"
```
Run it before code signing/notarisation so the binaries are signed with the rest. Verification needs Rosetta on arm64
runners (`softwareupdate --install-rosetta --agree-to-license`) for the SU2 check. SU2 and Gmsh binaries are not Developer-ID
signed upstream; sign them (`codesign --force --options runtime`) in the signing step.

## Project file type (.avides)
`Info.plist.documents.xml` holds the UTI and document-type keys for `.avides` (and the earlier `.acdx`) (TOML inside). Merge them into the app's `Info.plist` (and the iPad app's) and add `avides.icns` to `Contents/Resources`. The icon needs the Pareto logo rendered as a document icon; the Windows installer registers the type with `acd.ico` for now.
