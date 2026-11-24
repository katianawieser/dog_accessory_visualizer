# Dog Accessory Visualizer 🐕🎨

A web tool for trying color combinations on custom **biothane leashes and
collars**, written in Rust.

Makers who sell custom leashes offer dozens of colors in several styles, and
customers have a hard time picturing "a juniper leash with a lilac tip".
Existing tools ask customers to copy, paste and drag color swatches around a
design file. Here instead:

- the **maker** draws each product once from simple shapes (rectangles,
  rounded tips, triangles, circles) and adds the colors they sell;
- the **customer** taps a color, then taps a part of the leash, and gets a
  clear summary to order from ("Strap: Juniper, Tip: Lilac").

**Highlights**

- **One model for every style:** a product is shapes grouped into parts the
  customer colors. Single color, two tone and three-part collars are the
  same thing with a different number of parts; no special cases.
- **Parts that must match stay matched:** a collar's strap and its pointed
  end, or a leash's clip, D-ring and rivets, are one part. Pick "Brass" once.
- **Only real options:** each part offers its own palette (straps get
  biothane colors, hardware gets metal finishes), out of stock colors can't
  be picked, and limited ones are flagged.
- **Colors from the real material, not a printed card:** photograph a
  sample (iPhone HEIC works) and pick its color from what the app finds in
  the middle of the photo.
- **Sharp drawings at any size:** templates are drawn as SVG by pure Rust
  code, the same on a phone or a desktop.
- **Shaped by real use:** the roadmap came from reviewing how I'd been
  choosing a collar order by hand (asking an AI chat to recolor product
  photos), and where that broke down.

**Built with** Rust · Axum · SQLite (sqlx, migrations) · Askama
server-rendered templates · Pico CSS · the `image` crate. 153 tests. Design decisions and
trade-offs: **[docs/DESIGN.md](docs/DESIGN.md)**.

## Quick start

Needs Rust 1.85 or newer.

```bash
cargo run    # http://127.0.0.1:3001 (port 3001, so it can run beside Munchiko on 3000)
cargo test   # all tests run on in-memory SQLite
```

A brand-new `visualizer.db` starts with example colors and templates.
Settings: `DATABASE_URL` (default `sqlite:visualizer.db`), `ADDRESS`
(default `127.0.0.1:3001`) and `PHOTOS_DIR` (default `photos/`). To start
over, stop the app and delete `visualizer.db*` and `photos/`.

## Using the app

- **Templates** (home page): every product drawn with example colors; parts
  that share a palette get different colors, so two tone looks two tone.
  Templates with something to fix are marked **Draft** (customers won't see
  them). **New template** starts from a blank canvas, a leash or collar
  starter shape, or a copy of another template.
- **A template's page**: its drawing, what's left to fix, its name and
  canvas size, and its **parts** (Strap, Tip, Hardware…), each with the
  palette it offers. Renaming a part renames it on its shapes; a part that
  shapes still use can't be removed. Then the **shapes**: one row each
  (label, shape, position and size, side, color = a part or a fixed color),
  drawn in order, later rows on top. **+ Add a shape** adds a ready
  row (a square in the middle of the canvas), tick
  Remove, or move rows with ↑/↓. The drawing **follows as you type**
  (without JavaScript, a Preview button does the same); click a shape in
  the drawing to select it: **drag it to move it, or drag its corner
  square to resize it**; arrow keys nudge it (Shift: by 10), Delete
  removes it, ⌘/Ctrl+Z undoes, ⌘/Ctrl+C then V (or a row's ⧉) duplicates
  it. **Bigger drawing** helps with small parts like rivets. Nothing is saved until **Save shapes** (or Enter); while there are
  unsaved changes, a Save button sits next to the drawing, and leaving the
  page asks first. Templates with
  problems still save, as drafts. On wide screens the drawing stays in
  view while you scroll. Duplicate or delete from the bottom of the page.
- **Colors**: palettes and their colors. Add a palette, then add colors with
  the color picker and an availability (available, limited stock, out of
  stock). Edit or delete a color from its row. A palette that a template
  still offers can't be deleted; the page says which templates use it.
- **A color's photo**: on a color's Edit page, upload a photo of the real
  material. The app lists the main colors in the middle of the photo
  ("purple · 56%"); click one to use it. HEIC and AVIF photos are converted
  on a Mac (with the built-in `sips`); elsewhere, save them as JPEG first.

## How it works

| Idea | What it is | Example |
|------|-----------|---------|
| **Template** | A product shape: a canvas plus pieces drawn in order | "Leash: two tone" |
| **Zone** | A part the customer colors | Strap, Tip, Keeper |
| **Piece** | One shape, filled by a zone or a fixed color | Tip overlay (zone Tip), a hole (always dark) |
| **Palette** | A named set of swatches; each zone offers one | Biothane, Hardware finish |
| **Swatch** | A color for sale: name, hex, availability, optional material photo | Juniper `#2f6b5e`, Berry (limited) |
| **Design** | A customer's choice of swatch per zone | Strap: Juniper, Tip: Lilac |

Single color and two tone are not separate features: a single color
template has one zone, a two tone one has two. Shapes that must always match
(a collar's strap and its pointed end) share a zone, and so do a leash's
clip, D-ring and rivets: choosing "Brass" for the Hardware zone colors them
all. Out of stock colors can't be chosen; limited ones are flagged.

## Storage

Everything lives in one SQLite file, `visualizer.db`. Its structure is built
by numbered scripts in [migrations/](migrations/) (each runs once, and every
table is commented), so an older file is brought up to date when the app
starts. Six tables:

| Table | Holds | Rules the database itself enforces |
|-------|-------|-------------------------------------|
| `palettes` | Biothane, Hardware finish | names are unique, ignoring capitals |
| `swatches` | the colors, in the maker's order | color is `#rrggbb`; name unique within its palette; deleted with their palette |
| `templates` | name and canvas size | size is more than 0 |
| `zones` | a template's parts (Strap, Tip...) and the palette each offers | a palette can't be deleted while a part offers it |
| `pieces` | the shapes, in drawing order | each shape has exactly its own measurements; a piece is a part *or* a fixed color, never both; it can only use a part of its own template |
| `photos` | a record per material photo (the files are in `photos/`) | one photo per color; ids never reused; deleted with their color |

Only `src/db.rs` talks to the database. Saving a template replaces its parts
and shapes in one transaction, so a template is never half saved.

## Roadmap

- [x] **M1**: Domain models (templates, zones, shapes, swatches, designs), template checks, SVG drawing, example data; tests
- [x] **M2**: SQLite storage with migrations; palettes per zone (hardware finishes), color availability
- [x] **M3**: Maker pages for palettes and colors
  - [x] **M3a**: web server, template previews, palette and color pages (add, edit, rename, delete, availability)
  - [x] **M3b**: a photo of the real material that can set a color (screen colors are approximate)
- [x] **M4**: Maker template editor
  - [x] **M4a**: template pages: list (drafts marked), new (blank, leash or collar starter, or a copy of another), rename, canvas size, parts and their palettes, delete
  - [x] **M4b**: the pieces table: every shape in one form, add/remove/reorder rows, save as a draft with its problems listed, Preview button
  - [x] **M4c**: live preview while typing (a small script; the drawing and checks still come from Rust), click a shape to find its row
  - [x] **M4d**: drag and drop in the drawing (move, resize handle, arrow-key nudge), Delete, undo, duplicate (⌘C/⌘V or ⧉), a bigger drawing
  - [x] **M4e-1**: more shapes: rounded rectangle, clipped corners, and rings (D-rings, buckle frames)
  - [x] **M4e-2**: components sized from standard biothane widths (3/8"–1.5"): strap (whole or split A/B), classic and quick-release buckles, D-ring, keeper, nameplate, tip overlay, Fi mount, rivets, holes, leash clip and handle; new starters and examples incl. Fi-compatible collars
  - [x] **M4e-3**: templates keep their components (change the width, everything redraws; components slide back onto the strap); every example is now built from components
  - [ ] **M4f**: component tray: drag a component onto the strap, move it as one piece, Ungroup
- [ ] **M5**: Customer view: tap a color, tap a part; summary to copy into an order
- [ ] **M6**: Compare designs side by side; share a design by link
- [ ] **M7**: Hardware photos (clips, buckles) as pieces; texture photos on swatches
- [ ] **M8**: Polish: screenshots, design notes, v1.0

Ideas for later: engraving text on a nameplate piece.

Order and scope are planned together at each check-in. The roadmap was
reshaped after reviewing a manual approach (recoloring product photos in
chat; see docs/DESIGN.md).

## Project layout

```
docs/
  DESIGN.md   design decisions and trade-offs
migrations/   numbered SQL scripts that build the schema (commented)
src/
  lib.rs      crate root
  models.rs   templates, zones, pieces, swatches, designs + checks + tests
  render.rs   template + design → SVG (pure) + tests
  db.rs       SQLite repository: saves and loads the models + tests
  material.rs the main colors in the middle of a material photo + tests
  photos/       photo uploads: recognise, convert, thumbnail (copied from Munchiko)
  photo_colors.rs  a photo's main colors in CIE Lab (copied from Munchiko)
  demo.rs     example palettes, and the example templates (made by starters.rs)
  fixtures.rs hand-drawn templates for tests (test builds only)
  starters.rs ways to start a template: blank, leash or collar shapes + tests
  components.rs components sized from a strap width (buckle, Fi mount…) + tests
  editing.rs  changing a template's parts and shapes from the editor's forms + tests
  main.rs     opens visualizer.db and starts the web server
  web/        the Axum web app
    mod.rs      router, cross-site form check, error pages, static files
    forms.rs    reading forms (pure + tests)
    templates.rs template list, new template, the template editor page
    palettes.rs palette and color pages
    photos.rs   material photo upload, serving, "use this color"
    tests.rs    request tests on in-memory SQLite
templates/    Askama page templates
static/       Pico CSS, style.css, editor.js (the editor's live preview)

Files copied from Munchiko Calendar start with a note saying where from
(commit) and what changed; see docs/DESIGN.md, "Photos: copied, not shared".
```
