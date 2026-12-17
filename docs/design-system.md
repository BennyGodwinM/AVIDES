# UI design system

Tokens live in `crates/acd-ui/src/theme.rs` (`palette`, `apply`, `RADIUS`, `DUR`); the Mac and iPad ports must reuse them.

## Colour (dark = OLED)
| Token | Dark | Use |
|---|---|---|
| bg | `#000000` | canvas, so OLED pixels are off |
| panel | `#0a0a0a` | top bar, sidebar, status bar |
| card | `#121212` | raised surfaces |
| card_hover | `#1c1c1c` | hover, inputs |
| border | `#262626` | 1 px hairlines |
| text / dim | `#ececec` / `#8c8c8c` | primary / secondary text |
| accent | `#5a9cf8` | the only brand colour: selection, primary action, focus |
| good / warn / bad | `#4ac28a` / `#e0aa3a` / `#f06a6a` | status only, never decoration |

## Scales
- Spacing: 4, 8, 12, 16, 24 px. Card padding 12, page margin 14-16.
- Type: heading 19, body 13.5, small 11.5, mono 12.5. Section labels are small caps-style (`card_title`).
- Radius 8 (cards), 6 (controls). Motion 120-220 ms ease-out, opacity or position only.

## Layout rules
- The quick-controls sidebar appears only on live tabs (Overview, Diagram, 3D surface, Buildup, Trade study); form tabs (Editor, Requirements, OpenMDAO, Tools, Reports) use the full width.
- Plots: quiet grid, series colours from `series_color`, legends never overlap data.
- Screenshots for review: `tools/ui-shots.sh <outdir>`.

## Accessibility
Preferences live in `theme::Access` (saved to `<config>/acd/access.txt`) and are opened from the **Aa** button in the top bar. Every plot takes its colours from `theme::series_color` and line patterns from `theme::series_style`, so new plots inherit them.
- Colour-vision modes: Standard, Deuteranopia-safe and Protanopia-safe (Okabe-Ito), Tritanopia-safe.
- Line patterns: optional dashed/dotted cues so colour is never the only signal.
- High contrast: pure text, brighter borders and accent, thicker focus ring.
- Text and UI size: 0.8 to 1.6 zoom.
- Keyboard: Tab / Shift+Tab move focus, Space or Enter activates, arrows adjust sliders.

## Colour schemes
Selectable under **Aa**: Graphite (default OLED black and grey), Instrument (cockpit display: black, amber and green data), Blueprint (navy with white line work) and Paper (light). Each scheme defines the palette tokens above and a default plot series set; colour-vision modes and high contrast apply on top of any scheme.

## Type, notation and controls
- Fonts: Inter (UI) and JetBrains Mono (numbers and tables), bundled under the SIL OFL (see `crates/acd-ui/assets/fonts/LICENSES.md`).
- Engineering notation: `acd_core::symbols` (from the reports work) is the single table of symbols: a key, TeX-style markup and metadata, rendered by the UI and every report format. The UI rewrites ASCII labels such as `CD0` or `CLmax` into subscripted notation automatically (`notation::label`); add new symbols to the table, never per tab.
- Controls (`controls.rs`): Nuxt UI-style outline buttons with a hairline ring, soft pill badges, pill tab selection, 2 px accent focus ring; text and number inputs use the underline style (`controls::underlined`, switchable to Filled or Outlined under Aa).
- A live component gallery is under Aa, Component gallery.

## Inspector

On the live tabs a right-hand panel explains the slider under the pointer: symbol, name, value, unit, range, a plain-language help summary with typical values and the source. Hide or show it from the command palette ("Show or hide inspector").

The inspector is hidden on touch devices and in windows narrower than 1100 px, where it would squeeze the page.

Both side panels resize: drag the sidebar edge (double-click resets) and the inspector edge.

Panel sizes, the inspector side and its visibility are remembered between sessions (config folder on desktop, browser storage on the web). Dock the inspector left or right from the command palette.
