# AlmostPDF: a fork of PdfCraft

AlmostPDF is based on PdfCraft (MIT OR Apache-2.0).

Upstream changes come in through the git remote `upstream`.

## What changed, and why

### Brand removal

The upstream brand terms (`docs/brand/LICENSE-brand.txt`, removed with the files) require a modified
version to remove the upstream name, wordmark and mark and not to present itself as made or endorsed by
the upstream brand's owner. So this fork:

- deleted `docs/brand/` (all logo files and the brand licence text) and every use of those images
  (About dialog, Home screen, README header and footer);
- removed the brand name from everything a user sees: UI strings, window titles, the About dialog,
  the Help menu, the web page title, the README, the Windows install-folder default, installer metadata;
- removed the community links and menu items instead of repointing them: the Discord title-bar
  button, the Home community card, Help ▸ "Join the Discord", "web page" and "website", the About
  dialog's community links, the installer's about/help/update URLs and the AppStream homepage and
  contact URLs;
- turned the update check off: Help ▸ Check for updates is gone, the check at start never runs, and
  its Preferences row is removed, so the app never asks the upstream release feed for anything. The
  `update_check_at_start` setting is still read and written for compatibility, but has no effect;
- removed the release workflow's secret for the upstream services dispatch.

The upstream copyright notice stays: `LICENSE-MIT`, `LICENSE-APACHE` and `NOTICE` are byte for byte upstream's
(fork-specific licensing notes live in this file, not in `NOTICE`). `ATTRIBUTION.toml`, `ATTRIBUTION.md` and
`LICENSES.toml` no longer list the deleted brand files. The Windows file properties of `pdfcraft.exe` and
`pdfcraft-cli.exe` name both holders: "Copyright (c) AlmostWorks and the authors of the code AlmostPDF is built on.
MIT OR Apache-2.0." (`apps/*/build.rs`).

### Rename

What a user sees is called "AlmostPDF" instead of "PdfCraft": window and app titles, About, Help menu,
the user-visible strings, Windows file and product details, Start Menu and desktop shortcuts, Explorer
context-menu entries, the macOS bundle display name, the Linux desktop entry and AppStream name, the
web page title, the PDF `Producer` and exporter names.

### Icon

The app icon (all sizes in `assets/app-icon/`: `.ico`, `.icns`, the 1024 px PNG, the hicolor PNGs and the
SVG wrappers) is the AlmostCAD swirl instead of the upstream artwork. The swirl is the project owner's own
artwork and all rights in it are reserved: it is not under MIT OR Apache-2.0 (`assets/app-icon/LICENSE.txt`). Its
`ATTRIBUTION.toml` rows say so with the licence id `LicenseRef-All-Rights-Reserved`, which `cargo xtask assets` accepts
only for `kind = "icon"` entries under `assets/app-icon/` (`OWNER_LICENCE` in `xtask/src/assets.rs`). The Windows PDF file icon
(`pdfcraft-document.*`) is generic and unchanged.

### Links to the upstream project

None. Help, About, the CLI and the installer carry no link to the upstream project or its maker. The one
attribution line, "AlmostPDF is based on PdfCraft (MIT OR Apache-2.0).", is in About (and the macOS About
panel), this file and the README.

### Second rename pass

Everything the app creates or writes, and every id, now says AlmostPDF / AlmostWorks. Renamed:

- settings folder `AlmostPDF` (Linux/FreeBSD `almostpdf`), portable markers `AlmostPDF.portable` and
  `AlmostPDFData`, crash-recovery, dictionary and clipboard folders, the single-instance socket folder, the
  log file `almostpdf.log`, the OCR model folder `share/almostpdf/models`. There is no migration from the
  old folder names;
- app and bundle id `com.almostworks.almostpdf` (desktop entry, AppStream, MIME, Flatpak, icon files,
  macOS bundle id), `AlmostPDF.app`, the Windows app folder `AlmostPDF` (inside the `AlmostPDF` suite
  folder), registry keys (`AlmostPDF.Document`, `Software\AlmostPDF`), `AlmostPDFData`;
- release artifact names (`almostpdf-<version>-...`, `almostpdf-cli-...`, `almostpdf-web-...`), the nfpm
  package name, the WiX source `almostpdf.wxs`, the Info.plist keys `AlmostPDFVersion` and
  `AlmostPDFBuildCommit`, the DMG volume name;
- file properties: copyright "AlmostWorks", the OCR layer's CMap registry and name, the Create PDF print
  font names `AlmostPDFPrint<n>`, XFDF annotation names, the demo showcase file `almostpdf-showcase.pdf`;
- the DMG background, which showed the upstream logo and name, is redrawn with the AlmostPDF icon.

Markers written into PDFs now carry the AlmostPDF name, and the old ones are still read, so files saved
by the upstream program keep working (each has a test):

- wrapper comments around placed content: written `q %AlmostPDF` ... `Q %AlmostPDF`; `%PdfCraft` forms
  still recognised and removed with their mark (`crates/edit/src/place.rs`);
- the image-crop marker: written `AlmostPDFImageCrop`; `PdfCraftImageCrop` still read
  (`crates/edit/src/images.rs`);
- the XFDF extension namespace: written `urn:almostworks:almostpdf:xfdf`; the upstream namespace is still
  read (`crates/xfdf/src/xfdf.rs`).

Removed in this pass:

- Help ▸ GitHub (command `help.github`) and the engine's `LINKS` list, now empty;
- the CLI's "Upstream source" line and its attribution lines in `--version` and usage;
- the update check's release-page link (the update dialogs stay off) and the upstream update-app record;
- AppStream bugtracker, help and screenshot entries, and the AppImage update-information URL (set only
  when `GITHUB_REPOSITORY` is set);
- the signing tool's URL argument, the Gentoo overlay and CI badges in the README, the workspace
  `repository` field, links to upstream issues and repositories in `docs/`;
- the migration of old PrintCraft data folders.

Two built-in themes have the fork's own display names: "Sky" (upstream "ArtCraft") and "Slate" (upstream
"Adwaita"). Their ids and colors are unchanged, so a saved theme choice still applies. The theme crate is a copy
in `vendor/craft-theme` patched in from the root `Cargo.toml`; `vendor/craft-theme/NOTICE.md` lists the changes.

## Names that stay PdfCraft's, on purpose

Crates (`pdfcraft-*`), Rust identifiers (`PdfCraftApp`), module paths, the `pdfcraft` and `pdfcraft-cli`
executable names, the framework identity `pdfcraft` (`AppInfo`), the web host protocol (`pdfcraft:`
messages, `window.pdfcraft`), the environment variable names (`PDFCRAFT_*`), WiX element ids, the icon and
screenshot file names, the Flatpak module name and git build inputs from the upstream organisation
(`Cargo.toml`, `craft-i18n`) are unchanged. Renaming them would turn every upstream change into a merge
conflict.

## Licenses of what the program is built from

`tools/third_party_licenses.py` reads `cargo metadata` and writes `licenses/crates/<name>-<version>/` (the license
texts each package ships) and `licenses/crates/INDEX.md` (every package, its license and the option taken where it
offers a choice), and keeps a generated block of `[[document]]` entries for them in `LICENSES.toml`, so
`cargo xtask license-check` verifies their hashes. `vendor/craft-theme` has its documents there too. The script
fails on a package with no license text or a license outside the permissive list; for the few crates that publish
no license file it keeps the text of another version of the crate, of a sibling in the same repository, or the
license's standard text with the holders from the crate's `authors`, each with a `SOURCE.txt` in
`tools/license-fallbacks/`.

## Pull upstream updates

```sh
git fetch upstream && git merge upstream/main
```

Expect conflicts in the places this fork touched: `crates/ui-egui/src/{home.rs,chrome.rs,menus.rs,lib.rs,dialogs/about.rs,platform/updates.rs}`,
`crates/engine/src/{links.rs,commands.rs}`, `crates/ui-egui/tests/it/{links.rs,ui.rs,main.rs}`, the README, the
packaging files, `Cargo.toml` descriptions, and any new user-visible string that says "PdfCraft" (rename it to "AlmostPDF"; new
upstream links to the brand's web sites, community or update servers should not be taken).

## Not done / to know

- The upstream translation catalogs are not in this repository (they are fetched from a separate checkout at
  build time, `CRAFT_I18N_DIR`), so no language file was edited here. Their text still says "PdfCraft" and may
  contain the brand's name; with the English source strings changed, translated strings that no longer match
  fall back to English until the catalogs are updated.
- The screenshots in `docs/images/` were taken from upstream and show its name and, on the Home screen, its mark.
  Retake them (`cargo xtask screenshots`) before publishing.
- `.github/workflows/` still call upstream's reusable workflows; disable or replace them in the fork.
