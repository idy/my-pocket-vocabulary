# Assets

On Gizlet OS, rayui draws text in the Runtime's Gizlet Sans (`GIZLET_FONT_DIR`), which the app does not ship. Elsewhere it uses the fonts it embeds:

| Asset | Source | License |
| --- | --- | --- |
| Inter Regular and SemiBold, embedded by rayui | Inter, as shipped with the Gizlet Launcher | SIL OFL 1.1 (`licenses/Inter-OFL.txt`) |
| Space Grotesk Bold, embedded by rayui | Space Grotesk, as shipped with the Gizlet Launcher | SIL OFL 1.1 (`licenses/SpaceGrotesk-OFL.txt`) |
| Droid Sans Fallback, embedded by rayui | Droid Sans Fallback, as shipped with the Gizlet Launcher | Apache 2.0 (`licenses/DroidSansFallback-LICENSE.txt`) |
| `store/icon.png`, `store/cover.png`, `store/pattern.png` | Drawn from `store/art/*.svg` in this repository with `rsvg-convert` | MIT, with the code |
| `store/screenshots/*.png` | Captured from My Pocket Vocabulary with `tools/screenshots.sh`, showing textbooks from the online catalogue | MIT, with the code; the textbook content as published by idy/lingo |

The app ships no word lists. Textbooks, their pictures and recordings are downloaded at run time from `https://pocketlibrary.cc/my-pocket-vocabulary/`, published from [idy/lingo](https://github.com/idy/lingo).

Printable portrait A4 PDFs rasterize non-ASCII labels via `ab_glyph` (MIT / Apache-2.0) using the Runtime's Gizlet Sans (`GIZLET_FONT_DIR`) or host system fonts, falling back to standard PDF Helvetica without bundling font files.
