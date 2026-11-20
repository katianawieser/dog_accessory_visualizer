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

**Built with** Rust · (coming: Axum · SQLite with sqlx migrations · Askama
templates · Pico CSS). Design decisions: **[docs/DESIGN.md](docs/DESIGN.md)**.

## Quick start

Needs Rust 1.85 or newer.

```bash
cargo run    # M1: draws the example templates into demo/*.svg
cargo test
```

## How it works

| Idea | What it is | Example |
|------|-----------|---------|
| **Template** | A product shape: a canvas plus pieces drawn in order | "Leash: two tone" |
| **Zone** | A part the customer colors | Strap, Tip, Keeper |
| **Piece** | One shape, filled by a zone or a fixed color | Tip overlay (zone Tip), rivet (brass) |
| **Swatch** | A color for sale: name + hex (photo later) | Juniper `#2f6b5e` |
| **Design** | A customer's choice of swatch per zone | Strap: Juniper, Tip: Lilac |

Single color and two tone are not separate features: a single color
template has one zone, a two tone one has two. Shapes that must always match
(a collar's strap and its pointed end) share a zone.

## Roadmap

- [x] **M1**: Domain models (templates, zones, shapes, swatches, designs), template checks, SVG drawing, example data; tests
- [ ] **M2**: SQLite storage with migrations (templates, pieces, zones, swatches)
- [ ] **M3**: Maker pages: palette (colors with hex + optional material photo)
- [ ] **M4**: Maker template editor: add/edit/reorder pieces in a form with a live preview
- [ ] **M5**: Customer view: tap a color, tap a part; summary to copy into an order
- [ ] **M6**: Hardware: upload hardware photos (clips, buckles) as pieces
- [ ] **M7**: Compare designs side by side; share a design by link
- [ ] **M8**: Polish: screenshots, design notes, v1.0

Order and scope are planned together at each check-in.

## Project layout

```
docs/
  DESIGN.md   design decisions and trade-offs
src/
  lib.rs      crate root
  models.rs   templates, zones, pieces, swatches, designs + checks + tests
  render.rs   template + design → SVG (pure) + tests
  demo.rs     example templates and colors (original, made for this project)
  main.rs     M1 demo: writes demo/*.svg
```
