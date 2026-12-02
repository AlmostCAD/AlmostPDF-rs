# AlmostPDF app icon

<img src="hicolor/256x256/apps/com.almostworks.almostpdf.png" alt="AlmostPDF app icon: the AlmostCAD swirl" width="128">

**Artwork:** the AlmostCAD swirl (the project owner's artwork), centre-cropped square and set on a rounded tile
(corner radius 21.9 % of the side). It replaced the upstream icon in this fork (FORK.md).
Licence: [LICENSE.txt](LICENSE.txt).

**Tile:** Windows and Linux icons use the full-bleed rounded tile. macOS icons put it on Apple's grid (an 824 px
body centred on a transparent 1024 px canvas). The source photo is 627 px square, so the 512 px and 1024 px
sizes are upscaled; replace them from a larger swirl master when there is one.

## Files

| File | What it is |
|---|---|
| `pdfcraft.svg` | the 512 px tile (a PNG embedded in an SVG wrapper) |
| `pdfcraft-small.svg` | the same tile at 128 px, for places where size matters |
| `pdfcraft-1024.png` | 1024 px on Apple's grid; also the runtime Dock icon on macOS |
| `pdfcraft.icns` | macOS icon (16–1024 px) |
| `pdfcraft.ico` | Windows icon (16–256 px), embedded in `pdfcraft.exe` by `apps/pdfcraft/build.rs` |
| `pdfcraft-document.svg` | Windows PDF file icon master: a Lucide document outline, red badge and outlined PDF lettering; no font dependency |
| `pdfcraft-document.ico` | Windows PDF file icon (16–256 px), embedded as resource 2 in `pdfcraft.exe` |
| `hicolor/<n>x<n>/apps/com.almostworks.almostpdf.png` | Linux hicolor theme, 16–512 px; the 256 px one is the runtime icon on Windows and Linux |
| `hicolor/scalable/apps/com.almostworks.almostpdf.svg` | Linux scalable icon (copy of the master) |

Where it shows: `apps/pdfcraft/src/main.rs` sets the window icon (Dock, taskbar, Alt-Tab, launcher) and the
Wayland app id `com.almostworks.almostpdf`; `packaging/linux/com.almostworks.almostpdf.desktop` names the
hicolor icon.

Windows PDF files use resource 2 (`"pdfcraft.exe",-2`) when AlmostPDF is chosen as the default
reader; the app keeps resource 1. The document outline is adapted from Lucide `file-text`
1.49.0 (ISC); its badge and outlined lettering are original (`MIT OR Apache-2.0`), covered by
[LICENSE-document.txt](LICENSE-document.txt). Both icons are embedded, requiring no runtime
sidecar. This provides a file type icon; first-page thumbnails still need a thumbnail provider.

## Regenerate

The files here were made with ImageMagick from the swirl image (see above); `packaging/icons.sh` still describes
the upstream vector pipeline and would restore a vector master only if `pdfcraft.svg` is a real vector.
