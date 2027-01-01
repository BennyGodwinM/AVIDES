# Downloads

This guide is also available as a PDF and as LaTeX source, built from the same pages as the website.

| Format | File |
|---|---|
| PDF (A4, about 130 pages, with all figures and the bibliography) | [acd-user-guide.pdf](https://bennygodwinm.github.io/AVIDES/downloads/acd-user-guide.pdf) |
| LaTeX sources (XeLaTeX; includes figures, fonts and style files) | [acd-user-guide-latex.zip](https://bennygodwinm.github.io/AVIDES/downloads/acd-user-guide-latex.zip) |

Release builds attach the PDF to each [GitHub release](https://github.com/BennyGodwinM/AVIDES/releases),
so a PDF always matches the version it documents.

To rebuild the LaTeX source yourself: `sphinx-build -b latex docs docs/_build/latex`, then `make -C docs/_build/latex`
(needs XeLaTeX, `latexmk` and the TeX Gyre fonts). See [Building the guide](development/building-the-docs.md).

## Windows

Download `acd-<version>-windows-x64.msi` from the [releases page](https://github.com/BennyGodwinM/AVIDES/releases) and run it
(administrator approval is asked once). It installs for all users into `C:\Program Files\AVIDES`, adds a Start menu
folder and a **desktop shortcut** (both optional on the feature page), plus a taskbar pin. A wizard-style `-setup.exe` with the same options is attached to every release too, opens `.avides` files on double-click, and
adds `acd` to the PATH. A newer MSI replaces the installed version; the in-app updater does the same with a
UAC prompt. The portable zip needs no install and updates itself in place.

## macOS

Download `acd-<version>-macos-arm64.dmg` (Apple silicon: M1 and later) or `acd-<version>-macos-x64.dmg`
(Intel) from the [releases page](https://github.com/BennyGodwinM/AVIDES/releases), open it
and drag **AVIDES** onto the Applications shortcut. macOS 11 or later. The app includes
its own Python and OpenMDAO runtime, so nothing else needs installing. Double-clicking a `.avides` project file in Finder opens it in AVIDES.

Builds are not notarized unless the project has Apple signing credentials configured. If macOS says the app
cannot be opened because the developer cannot be verified, right-click (or Control-click) the app in
Applications, choose **Open**, then **Open** again; this is needed only the first time. Alternatively, run
`xattr -dr com.apple.quarantine "/Applications/AVIDES.app"`.

The command line tools live inside the app: `/Applications/AVIDES.app/Contents/MacOS/acd`.
To use them as `acd`, add a link, for example
`ln -s "/Applications/AVIDES.app/Contents/MacOS/acd" /usr/local/bin/acd`.

## Checking a download

Each release lists the SHA-256 of every file in `SHA256SUMS.txt`: compare it with `sha256sum <file>` (Windows: `Get-FileHash <file>`). Once releases are signed, `SHA256SUMS.txt.minisig` is attached too and `minisign -Vm SHA256SUMS.txt -P <the key in packaging/update-key.pub>` checks it; the in-app updater does this itself. A parts list of each program (`acd-<version>-sbom.zip`) and the full source with all dependencies (`acd-<version>-source-vendored.tar.gz`) are on the same page.

## Updating

Settings > Updates shows the version you are running. The app looks for a new release at startup and again every six hours while it is open (turn it off in the update
dialog or with `acd update --startup-check off`). When a newer version exists a **Software update** window opens:

- the new and current version, the release date, and how many releases you are behind;
- the **download size** and **how long the update should take** (download at a typical connection speed, checksum
  verification and install; the figure is replaced by a live estimate once the download is running);
- **what changed**, grouped as Added, Changed and Fixed with one-line summaries (hover a line for the full entry, "Show all"
  for the rest), covering every release since yours;
- buttons **Update now**, **Remind me later** and **Skip this version**.

"Remind me later" leaves a small card in the bottom-right corner so the update is one click away; it comes back as a
new prompt when a still newer release appears. Nothing is installed unless you accept. On "Update now" the app
downloads the MSI (installed copies) or the zip (portable copies) on Windows, or the disk image for your Mac's architecture
(arm64 or x64) on macOS, with a progress bar, speed and time remaining (you can keep working or cancel), verifies it against
the release's `SHA256SUMS.txt`, then closes, installs and restarts. After the restart a **what's new** card shows the changes
once. On macOS the app bundle is replaced in place (or in /Applications if its folder is not writable); if neither is
writable the disk image opens so you can drag the app across. From a terminal: `acd update` shows what is new,
`acd update --install` installs it.

### The browser version

Every deploy of the web app publishes a `version.json` marker. An open tab (or the home-screen app on an iPad) checks it
at start and every ten minutes; when a newer build exists a **Software update** card shows what changed and offers
**Reload now** (which clears the offline cache first so the new files really load) or **Later** (a small card stays in
the corner). Save or download your project before reloading.
