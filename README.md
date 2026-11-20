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

**Built with** Rust · Axum · SQLite (sqlx, migrations) · Askama
server-rendered templates · Pico CSS. Design decisions:
**[docs/DESIGN.md](docs/DESIGN.md)**.

## Quick start

Needs Rust 1.85 or newer.

```bash
cargo run    # http://127.0.0.1:3001 (port 3001, so it can run beside Munchiko on 3000)
cargo test   # all tests run on in-memory SQLite
```

A brand-new `visualizer.db` starts with example colors and templates.
Settings: `DATABASE_URL` (default `sqlite:visualizer.db`) and `ADDRESS`
(default `127.0.0.1:3001`). To start over, stop the app and delete
`visualizer.db*`.

## Using the app

- **Templates** (home page): every product drawn with example colors; parts
  that share a palette get different colors, so two tone looks two tone.
- **Colors**: palettes and their colors. Add a palette, then add colors with
  the color picker and an availability (available, limited stock, out of
  stock). Edit or delete a color from its row. A palette that a template
  still offers can't be deleted; the page says which templates use it.

```
```

## How it works

| Idea | What it is | Example |
|------|-----------|---------|
| **Template** | A product shape: a canvas plus pieces drawn in order | "Leash: two tone" |
| **Zone** | A part the customer colors | Strap, Tip, Keeper |
| **Piece** | One shape, filled by a zone or a fixed color | Tip overlay (zone Tip), rivet (brass) |
| **Palette** | A named set of swatches; each zone offers one | Biothane, Hardware finish |
| **Swatch** | A color for sale: name, hex, availability (photo later) | Juniper `#2f6b5e`, Berry (limited) |
| **Design** | A customer's choice of swatch per zone | Strap: Juniper, Tip: Lilac |

Single color and two tone are not separate features: a single color
template has one zone, a two tone one has two. Shapes that must always match
(a collar's strap and its pointed end) share a zone, and so do a leash's
clip, D-ring and rivets: choosing "Brass" for the Hardware zone colors them
all. Out of stock colors can't be chosen; limited ones are flagged.

## Roadmap

- [x] **M1**: Domain models (templates, zones, shapes, swatches, designs), template checks, SVG drawing, example data; tests
- [x] **M2**: SQLite storage with migrations; palettes per zone (hardware finishes), color availability
- [ ] **M3**: Maker pages for palettes and colors
  - [x] **M3a**: web server, template previews, palette and color pages (add, edit, rename, delete, availability)
  - [ ] **M3b**: a photo of the real material that can set a color (screen colors are approximate)
- [ ] **M4**: Maker template editor: add/edit/reorder pieces in a form with a live preview
- [ ] **M5**: Customer view: tap a color, tap a part; summary to copy into an order
- [ ] **M6**: Compare designs side by side; share a design by link
- [ ] **M7**: Hardware photos (clips, buckles) as pieces; texture photos on swatches
- [ ] **M8**: Polish: screenshots, design notes, v1.0

Ideas for later: engraving text on a nameplate piece; drag to move pieces
in the editor (presentation only).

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
  demo.rs     example templates and palettes (original, made for this project)
  main.rs     opens visualizer.db and starts the web server
  web/        the Axum web app
    mod.rs      router, cross-site form check, error pages, stylesheets
    forms.rs    reading forms (pure + tests)
    home.rs     template previews
    palettes.rs palette and color pages
    tests.rs    request tests on in-memory SQLite
templates/    Askama page templates
static/       Pico CSS + style.css
```
