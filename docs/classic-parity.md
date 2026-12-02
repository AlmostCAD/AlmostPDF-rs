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
| Commands named in the tables below (159 of the 168: a row such as Rotate Left / Right counts once) | 131 | 17 | 11 |
| Markup kinds the classic writes into the PDF (30) | 20 (3 before this round) | 7 (24 before) | 3 |
| AI control actions (16) | 16 (one refusal before this round: a measurement's color) | 0 | 0 |

The biggest gaps for someone working a drawing set: markups written here other than Cloud+, deltas and symbols were
foreign to the classic (it showed them but could not edit them), measurements took no color, and the classic's
Dimension, Arc, shop stamps, Tool Chest and Insert Sheet Index are not here. The ordered list is at the end.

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
| `text`, `callout` | FreeText | Text box, Callout | partly: drawn and edited here, foreign to the classic once written or changed here | buildText, buildCallout |
| `stamp` | Stamp | Add a stamp | partly: the standard stamps, not the shop's (APPROVED AS NOTED, REVISE & RESUBMIT, FIELD VERIFY ... with name and date, `data/stamps.json`) | buildStamp, `ui/stamps.js` |
| `image` (Signature) | Stamp + /JDPDF_Asset | Fill & Sign: sign | partly: foreign to the classic | buildImage |
| `replace` | StrikeOut + text | Replace text | partly: written as a caret and strikeout pair, foreign to the classic | buildStrike |
| `link` | Link | Add or edit links | partly: a standard link, foreign to the classic | buildLink |
| `arc` | PolyLine | none | missing | buildArc |
| `dimension` | Line with the real length | none | missing | buildDimension |
| `qr` | Stamp | none | missing | buildQr |
| `redact` | Redact | Redact text and images | partly: a standard mark, foreign to the classic | buildRedact |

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
| Dimension | none | missing |
| Text Box, Callout, Note | Add a text box, Add a callout, Add a sticky note | partly (text box and callout foreign to the classic) |
| Strikeout, Underline, Squiggly | the same | ported |
| Replace Text | Replace text | partly |
| Revision Delta | Measure panel > Delta | ported |
| Stamp | Add a stamp | partly: no shop stamps with name and date |
| Signature | Fill & Sign: sign | partly |
| QR Code | none | missing |
| Tool Chest | none | missing (`ui/toolchest.js`: saved markups to place again, the shop's sets) |
| Symbols | Measure panel > Symbol | ported |
| Link | Add or edit links | partly |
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
| Export Markups (CSV) | Export measurements as CSV | partly: measurements only; the classic writes every markup (the hub's AI control writes the classic's CSV itself) |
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

1. **Markups made here open editable in the classic, and the classic's stay its own after a change here.** Done this
   round for shapes, lines, clouds, ink, text markups, notes, measurements and counts. Left: text boxes and callouts
   (fonts, rotation and the leader), stamps, signatures, Replace Text, links and redaction marks.
2. **Measurement color.** Done this round (the measure tools' colors, AI control's `color`).
3. **The shop's stamps** (APPROVED, APPROVED AS NOTED, REVISE & RESUBMIT, REJECTED, FIELD VERIFY, REVISED ... with the
   name and date), written as the classic's `stamp` so each program edits the other's.
4. **Dimension** (a dimension line with its real length in feet and inches at the page's scale).
5. **Export Markups (CSV) of every markup** from the program itself (now only the hub's AI control writes it).
6. **Tool Chest** (saved markups to place again).
7. **Insert Sheet Index.**
8. **Compare Revisions as the classic shows it** (the overlay and the clouds round what changed).
9. **Arc.**
10. **Highlight All Hits and the shop's Find by Pattern.**
11. **Drawing-set templates** (New from Template, Save as Template, Insert Pages from Template).
12. **Page Size** (resize pages to a paper size).
13. **Text boxes, callouts and stamps per-tool default looks kept by the program** (the classic's `TOOL_DEFAULTS` and
    its saved tool styles).
14. **QR Code.**
15. **Remove Blank Pages, Collate Duplex Scan, Straighten Pages as one command each.**
16. **Save Flattened Copy as one command; Fill From CSV (a copy per row); Batch Process's steps.**
