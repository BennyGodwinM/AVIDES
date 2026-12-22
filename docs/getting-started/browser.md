# Use it in a browser

The whole app also runs in a web browser, with nothing to install. Open
<https://bennygodwinm.github.io/AVIDES/app/> in Safari on an iPad, or in Chrome, Edge or Firefox on any computer.
It is the same interface as the desktop app, compiled to WebAssembly, and everything runs on your device: no project data is sent to a server.

## What works

- Sizing, the constraint diagram, the 3D surface, the weight buildup, requirements, the editor, trade studies and the compliance views.
- **Optimize**: the built-in Rust optimizer (SLSQP-class) that needs no Python. It reaches the same optimum as the OpenMDAO engine on the bundled examples. It also runs `[mdo.geometry]` studies, drag buildups, design of experiments, parametric studies and cost inputs. Only SLSQP is selectable in the browser; COBYLA and trust-constr need the OpenMDAO engine, and any run the native optimizer cannot do reports that it needs the desktop app.
- **Open… and Save as…**: Open picks an `.avides` (or older `.acdx` or `.toml`) project from your device; Save as downloads one. On an iPad the file goes to Files through the share sheet.
- **Reports**: PDF (summary and full buildup), Excel, HTML, JSON and CSV are built in the browser and downloaded.

## What needs the desktop app

- The OpenMDAO (Python) engine and everything that depends on it.
- External tools: SU2, AVL, XFOIL, OpenVSP, ASWING, DUST, MBDyn, MYSTRAN and CalculiX. The Tools tab shows them as desktop only.
- Model import by file path, output folders, self-update and saved user presets. The browser version has no file system.

## Add it to the iPad home screen

In Safari tap Share, then **Add to Home Screen**. AVIDES then opens full screen like an app, with its own icon.

## Starting, opening and saving projects

The **Project** menu at the top left of the header (on a phone it reads **File**) has **New project**, **New from class** (fighter, trainer, transport, bomber, patrol, UAS, light), **Open…** and **Save as…**. The same actions are in the sidebar. The light or dark choice is yours alone: the browser version never follows the system appearance, so it does not change when iPadOS switches between light and dark.

## Offline and remembered projects

After the first visit the app is cached by the browser and opens without a connection (a new version appears on the next visit). Your current project and the light or dark choice are kept in the browser's local storage, so closing the tab or the iPad app and coming back restores where you were. Local storage belongs to one browser on one device, so use **Save as…** to keep a project permanently or move it elsewhere.

## On a network with no internet

The browser app is a folder of static files and needs nothing from the internet. To host it yourself:

1. Build it on a connected machine with `tools/build-web.sh web-dist` (the build lists what it needs at the top of that script), then zip the `web-dist` folder and carry it across.
2. Serve the folder with any web server, for example `python3 -m http.server 8080 --directory web-dist`, and open `http://localhost:8080/`. The server must send `.wasm` files as `application/wasm`; Python's does.
3. Opening `index.html` straight from disk does not work: browsers do not load WebAssembly from a `file:` address.

The app is kept for offline use only when served over `https` or from `localhost`.

While it runs, the page asks its own server for `version.json`, at start and every ten minutes, to offer a reload after a new build. To stop that, turn off **Settings > Updates > Check for updates automatically**. Nothing else is contacted unless you set up cloud sync or follow a link.

Every change to the app is checked for this: the built files may not name outside addresses that are not on a reviewed list, and the browser journeys run with everything but the local server blocked.

## Screen sizes

The layout follows the window: on a phone or an iPad in portrait or split view the sidebar becomes a drawer that slides over the content (tap the menu button, tap outside to close), the title shortens, and the tab strip scrolls. The first touch switches to bigger buttons, sliders and tabs. Resizing the window, rotating the iPad or changing the browser zoom re-lays everything out immediately and keeps the picture sharp on high-density screens.

## Speed and limits

The browser build runs on one thread, so large trade studies take longer than on the desktop and the window pauses while they run. Touch works throughout: tap to select, drag sliders, pinch is not needed. Install the desktop app ([Install](install.md)) for the full tool set.
