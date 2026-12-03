# The classic AlmostPDF, command by command

The classic AlmostPDF (JavaScript, `src/` of its repository) is the behaviour this program matches. This page lists
what a person uses in the classic and whether this program has it: **ported** (works the classic's way, its words,
and what it writes into the PDF reopens as the classic's own), **partly** (here, but not the classic's way or not
two-way with it), or **missing**. "Classic file" is where the classic does it (under its `src/`).

Survey made from the classic's command list (the hub's Ctrl+K rows, 168 commands), its ribbon (`ui/ribbon.js`), its
tool defaults (`ui/workspace.js` `TOOL_DEFAULTS`), its markup writer (`pdf/annots.js`, `pdf/appearance.js`) and its
AI control (`ui/automation.js`), against this program's command registry (`crates/engine/src/commands.rs`), its
automation tools (`crates/automation`) and the hub's AI control of it (the hub's `src/almostpdf-rs/ai.js`).

## Headline

| | Ported | Partly | Missing |
|---|---:|---:|---:|
| Commands named in the tables below (159 of the 168: a row such as Rotate Left / Right counts once) | 138 (131 before round 2) | 11 (17) | 10 (11) |
| Markup kinds the classic writes into the PDF (30) | 28 (20 before round 2, 3 before round 1) | 0 (7) | 2 (3) |
| AI control actions (16) | 16 | 0 | 0 |

Round 1 made the standard markups two-way and gave measurements a color. Round 2 made the rest two-way (text boxes,
callouts, stamps, signatures, Replace Text, links, redaction marks), added the shop's stamps, Dimension and Export
Markups (CSV). The biggest gaps left for someone working a drawing set: the Tool Chest, Insert Sheet Index and the
classic's Compare overlay. The ordered list is at the end.

## Markups into the PDF

The classic writes every markup as one standard annotation with its JSON in `/JDPDF` and `/M` equal to the JSON's
`modified`; it reads back as its own only the annotations where both are there and agree (`pdf/annots.js`
`readAnnot`). Two-way means: a markup made here opens editable in the classic, and one the classic made stays its own
after it is changed here (`crates/annot/src/classic.rs`).

| Classic type | Shown as | Here | Two-way | Classic file |
|---|---|---|---|---|
| `rect`, `ellipse` | Square, Circle | Rectangle, Oval | ported (this round) | `pdf/appearance.js` buildBoxShape |
| `line` (Line, Arrow tools) | Line with /LE heads | Line, Arrow | ported (this round) | buildLineLike |
| `polyline` | PolyLine | Connected lines | ported (this round) | buildLineLike |
| `polygon`, `cloud` | Polygon (cloud: /BE) | Polygon, Cloud | ported (this round) | buildPolygonLike |
| `pen`, `highlighter` | Ink | Draw freehand, Freehand highlight | ported (this round) | buildInk |
| `texthl` | Highlight | Highlight text | ported (this round) | buildTextHighlight |
| `strikeout`, `underline`, `squiggly` | StrikeOut, Underline, Squiggly | the same | ported (this round) | buildStrike, buildTextLine |
| `note` | Text | Sticky note | ported (this round) | buildNote |
| `m-length`, `m-polylength`, `m-area` | Line, PolyLine, Polygon with /Measure | Measure distance, perimeter, area | ported (this round) | buildLineLike, buildPolygonLike, `pdf/measure.js` |
| `m-count` | Ink | Count | ported (this round) | buildCount |
| `cloudplus`, `delta`, `symbol` | Polygon, Polygon, Stamp | Measure panel: Cloud+, Delta, Symbol | ported | buildCloudPlus, buildDelta, buildSymbol |
| `text`, `callout` | FreeText | Text box, Callout | ported (round 2): one the classic wrote is made this program's own before it is first changed here (border and background swap between `/C`, `/IC` and `/DA`) | buildText, buildCallout |
| `stamp` | Stamp | Add a stamp: the shop's stamps (SHOP) and the standard ones | ported (round 2): the shop's (APPROVED AS NOTED, REVISE & RESUBMIT, FIELD VERIFY ... with name and date, its `data/stamps.json`) drawn from their JSON as the classic draws them; the standard ones carry its JSON and the classic draws them in its stamp style | buildStamp, `ui/workspace.js` stampPayload |
| `image` (Signature) | Stamp + /JDPDF_Asset | Fill & Sign: sign | ported (round 2): a drawn or typed signature is painted into the PNG the classic keeps; a picture signature gives its own picture. A typed or picture signature on a turned page stays foreign | buildImage |
| `replace` | StrikeOut + text | Replace text | ported (round 2): the strikeout of the caret and strikeout pair is the classic's replace with the caret's words; the caret stays foreign to the classic (it draws its own). The classic's own is drawn here from its JSON | buildStrike |
| `link` | Link | Add or edit links | ported (round 2): a web address or a page (`/Dest`); a GoTo action, or a file link not the classic's, stays foreign | buildLink |
| `arc` | PolyLine | none | missing | buildArc |
| `dimension` | Line with the real length | Measure panel > Dimension | ported (round 2): drawn from its JSON as the classic draws it, its length at the page's scale where it starts | buildDimension |
| `qr` | Stamp | none | missing | buildQr |
| `redact` | Redact | Redact text and images | ported (round 2): a mark over one box; one over several lines stays foreign (the classic marks one box at a time) | buildRedact |

Drawn here from the classic's JSON, centred words may sit up to about a point aside and a size fitted to a box may differ
by a few percent: the classic measures Helvetica with its kerning pairs, which this program's standard fonts don't carry.

Markup properties (the classic's Properties panel, `ui/props.js`): color, fill and fill opacity, width, opacity,
dash, line heads, font size, font color, alignment, rotation, cloud arc, lock, subject, comment, replies and review
status (Open, Question, Accepted, Rejected, Completed). Here: all of these through the comment properties, except the
cloud arc (here a cloud intensity, written back as the classic's arc only when it was the classic's own) and the
classic's per-tool default looks (`TOOL_DEFAULTS`): new lengths are blue and areas green in both now, but a person
cannot save a look per tool here (the classic keeps them in its preferences and the Tool Chest).

## Commands

### File menu and quick bar (`ui/workspace.js`, `ui/document.js`, `ui/print.js`)

| Classic | Here | State |
|---|---|---|
| Open, New Blank PDF, Save, Save As, Close, Print, Preferences, About | File menu, the same | ported |
| Save Flattened Copy | Flatten comments, then Save as | partly: two steps |
| Document Properties, Security, Clean Up Document | Document properties, Protect, Remove hidden information | ported |
| Undo, Redo | Edit menu | ported |

### MARKUP (`ui/ribbon.js`, `view/tools/*.js`, `ui/review.js`, `ui/toolchest.js`)

| Classic | Here | State |
|---|---|---|
| Select, Hand, Zoom Window, Select Text | Select, Hand, Marquee zoom, text selection | ported |
| Edit Text, Edit Paragraph, Add Text, Edit Objects, Edit Image, Add Image | Edit text & images, Add text, Add image | ported |
| Pen, Highlighter, Highlight Text, Eraser | Draw freehand, Freehand highlight, Highlight text, Erase drawings | ported |
| Line, Arrow, Polyline, Rectangle, Ellipse, Polygon, Cloud | the same | ported |
| Cloud+ | Measure panel > Cloud+ | ported |
| Arc | none | missing |
| Dimension | Measure panel > Dimension | ported (round 2) |
| Text Box, Callout, Note | Add a text box, Add a callout, Add a sticky note | ported (round 2) |
| Strikeout, Underline, Squiggly | the same | ported |
| Replace Text | Replace text | ported (round 2; its caret is foreign to the classic) |
| Revision Delta | Measure panel > Delta | ported |
| Stamp | Add a stamp (the shop's stamps first, with name and date) | ported (round 2) |
| Signature | Fill & Sign: sign | ported (round 2) |
| QR Code | none | missing |
| Tool Chest | none | missing (`ui/toolchest.js`: saved markups to place again, the shop's sets) |
| Symbols | Measure panel > Symbol | ported |
| Link | Add or edit links | ported (round 2) |
| Snapshot | Take a snapshot | ported |
| Compare Revisions | Compare files | partly: a report and marks, not the classic's overlay with clouds round the changes (`ui/compare.js`) |
| Delete, Show Markups, Markups List | Delete, Hide all comments, Comments panel | ported |
| Import / Export Markups (FDF) | Import comments, Export all comments | ported |
| Copy, Cut, Paste, Duplicate, Select All, Bring to Front, Send to Back, Lock, Unlock, Paste Picture | the comment menu | ported |
| Mark for Redaction, Mark Text for Redaction, Apply Redactions | Redact text and images, Find text and redact, Apply redactions | ported |

### MEASURE (`ui/workspace.js`, `ui/panels.js`, `ui/appdialogs.js`, `core/units.js`)

| Classic | Here | State |
|---|---|---|
| Set Scale (the shop's scale list, feet and inches) | Set measurement scale, the shop's list | ported |
| Calibrate | Measure panel > Calibrate | ported |
| Scale Zone | Measure panel: zones, Remove, Re-measure | ported |
| Snap to Drawing | Measurement snapping | ported |
| Length, Polylength, Area, Count | Measure distance, perimeter, area, Count | ported; color: partly before this round (fixed blue, no color from AI control) |
| Measurements (totals by subject) | Measure panel totals | ported |
| Export Markups (CSV) | Export markups (CSV)… (Measure panel, command list; `comment_export_csv`) | ported (round 2): the classic's 17 columns, every markup |
| Export Takeoff (JSON) | Export Takeoff | ported |

### PAGES (`ui/pagetools.js`, `ui/pagedialogs.js`, `ui/sheetset.js`, `ui/stamps.js`, `ui/scantools.js`, `ui/templates.js`)

| Classic | Here | State |
|---|---|---|
| Rotate Left / Right | Rotate pages | ported |
| Insert Blank, Insert PDF, Duplicate, Delete, Extract, Combine, Replace, Split | the same | ported |
| Sheet Numbers & Titles | Sheet numbers and titles | ported |
| Insert Sheet Index | none | missing (`ui/sheetset.js`: a page listing every sheet's number and title) |
| Crop | Crop pages | ported |
| Page Size | Set page boxes | partly: boxes only, no resize to a paper size |
| New from Template, Save as Template, Insert Pages from Template | none (the PDF's own page templates are a different thing) | missing (`ui/templates.js`) |
| Watermark, Header & Footer, Page Numbers, Bates, Update, Remove | the same | ported |
| Export Pages as Images, New PDF from Images, Insert Images as Pages | Export to image, Create PDF from images, Insert pages from file | ported |
| Remove Blank Pages | none | missing |
| Collate Duplex Scan | none | missing |
| Straighten Pages | Enhance scanned file | partly |
| Recognize Text (OCR), Reduce File Size | the same | ported |
| Repair | none (files are repaired as they open) | partly |
| Batch Process | Action Wizard | partly: other steps and words |
| First, Previous, Next, Last Page | the same | ported |

### VIEW (`ui/viewmarkup.js`, `ui/findpattern.js`, `ui/document.js`, `ui/layers.js`, `ui/tags.js`)

| Classic | Here | State |
|---|---|---|
| Fit Page, Fit Width, Actual Size, Zoom In, Zoom Out | the same | ported |
| Continuous, Single Page, Two Pages, Two Pages with Cover, Full Screen | the same | ported |
| Left / Right Panel, Pages, Markups Panel, Layers, Bookmarks, Attachments | the side panels | ported |
| Find Text | Find | ported |
| Find by Pattern | Advanced search | partly: no shop patterns (duct sizes, equipment tags) |
| Highlight All Hits | none | missing |
| Previous View, Add Bookmark | the same | ported |
| Tag Document, Reading Order, Accessibility Check, Alt Text | Accessibility tools | ported |

### FORMS (`ui/formcommands.js`, `ui/formdesign.js`, `ui/certsign.js`, `ui/signpanel.js`)

| Classic | Here | State |
|---|---|---|
| Highlight Fields, Reset Form | the same | ported |
| Prepare Form, Detect Fields, Tab Order, Align, the seven field kinds | Prepare a form and its fields | ported |
| Export / Import Form Data, Fill From CSV | Export / Import form data, Merge data files | partly: no fill of one copy per CSV row |
| Signatures, Sign with Certificate, Signatures Panel, Create / Use Digital ID, Trusted Certificates | Digitally sign, Signatures panel, the IDs | ported |

## AI control

The hub's `almostpdf` tool has the same 16 actions on both programs: state, open, close, read, look, find, text,
markup (16 kinds), measure, scale, pages, sheets, export (pdf, extract, csv, takeoff, fdf), save, undo, redo. Its one
refusal here was a color for a length, polylength or area (`NOT_YET.measure_color` in the hub's `ai.js`); measuring
takes a color now, as in the classic (`ui/automation.js` `#measure`).

## What is left, in order

The order a person working a drawing set would miss them:

1. **Tool Chest** (saved markups to place again, the shop's sets: `ui/toolchest.js`).
2. **Insert Sheet Index** (a page listing every sheet's number and title, with links: `pdf/sheetindex.js`).
3. **Compare Revisions as the classic shows it** (the overlay and the clouds round what changed).
4. **Arc.**
5. **Highlight All Hits and the shop's Find by Pattern.**
6. **Drawing-set templates** (New from Template, Save as Template, Insert Pages from Template).
7. **Page Size** (resize pages to a paper size).
8. **Text boxes, callouts and stamps per-tool default looks kept by the program** (the classic's `TOOL_DEFAULTS` and
   its saved tool styles).
9. **QR Code.**
10. **Remove Blank Pages, Collate Duplex Scan, Straighten Pages as one command each.**
11. **Save Flattened Copy as one command; Fill From CSV (a copy per row); Batch Process's steps.**
12. **The last pieces of two-way markups:** Replace Text's caret (the classic draws its own), a redaction mark over
    several lines, a typed or picture signature on a turned page, and Helvetica's kerning in what is drawn from the
    classic's JSON.

Done in round 1: the standard markups two-way, measurement color. Done in round 2: the rest of the markups two-way, the
shop's stamps, Dimension, Export Markups (CSV).

Where round 2 stopped: the annotation crate's tests (classic::shop, classic::standard, the classic's golden fixtures)
pass and the engine and automation crates build. Not yet run: clippy over the four crates, the automation and engine
tests, the UI crate's build and tests (the stamp palette's SHOP group, the Measure panel's Dimension, Export markups
(CSV)), a check of a file made here with the classic's own loader, and the hub's e2e. Items 1 and 2 above (Tool Chest,
Insert Sheet Index) were not started.
