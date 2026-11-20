# Project context for Claude

Dog Accessory Visualizer is a Rust web tool for trying color combinations on
custom biothane leashes and collars (and later other pieces). A **maker**
draws a product template once from simple shapes and adds the colors they
sell; a **customer** taps a color, then taps a part, to see the finished piece.
See README.md for the model and roadmap, docs/DESIGN.md for decisions.

It replaces a manual workflow: a Canva "leash simulator" (copy a swatch,
paste it onto the page, drag it onto the leash) that is bulky and confusing.

## Who I am and how we work
- I'm Katiana, a software engineer moving toward product/project/program
  management. Like Munchiko Calendar (`~/munchiko-calendar`), this is a
  **portfolio demo**, so I need to understand and explain every design choice.
- Follow Munchiko's structure and rules unless a decision below says otherwise.
- Build in **milestones**. After each one, explain what was built and why, in
  terms I could repeat in an interview. Don't race ahead to the next milestone
  without checking in.
- Keep code idiomatic and well-commented, with unit tests for logic.
- Commit at the end of each milestone with a clear message.
- **JS is fine for presentation, but keep the logic in Rust** (server
  endpoints / rendered HTML or SVG + Rust tests); JS calls them and updates
  the page.
- I use **Firefox on macOS** as my main browser; check browser-side changes
  there, not only Chrome.

## Respecting other people's IP
- The reference images (a company's Canva leash simulator and color card) are
  inspiration only. Don't copy their product photos, logos, color names list
  or layouts into the repo. Example templates, colors and hardware in
  `src/demo.rs` (and any future seed data/screenshots) are made for this project.
- Hardware photos uploaded by a maker are the maker's own data (gitignored,
  like Munchiko's `photos/`).

## Decisions already made (2026-11-20)
- Stack as Munchiko: Rust 2024 (MSRV 1.85), Axum, SQLite via sqlx with
  migrations, Askama server-rendered templates, Pico CSS, small optional scripts.
- **Localhost first:** one maker, no logins. The customer view is a separate
  read-only page so it can go online later without a redesign.
- **Customer applies colors by "tap a swatch, tap a part"**: same on phone and
  desktop, no drag-and-drop.
- **Maker builds templates with a form + live SVG preview**: parts from a
  fixed set of shapes, sizes and positions in number fields; geometry and
  validation in Rust. (Drag-to-move could come later as presentation only.)
- **Swatch = name + hex, with an optional photo** of the real material for its
  texture.
- Model: a `Template` has `zones` (what the customer colors: "Strap", "Tip")
  and `pieces` (shapes drawn in order, later on top). A piece's `Fill` is a
  zone or a fixed hex (rivets, hardware). Single color vs two tone is just one
  zone vs two. A `Design` maps zone → swatch.
- `models` and `render` stay free of database/web code so they're easy to test.

## Status
- **M1 done:** `src/models.rs` (Hex, Swatch, Shape {Rect, RoundedEnd,
  Triangle, Circle}, Side, Fill, Piece, Zone, Template with `problems()` listing
  every problem in maker-friendly words, Design with paint/summary/is_complete;
  names compare ignoring case and spaces), `src/render.rs` (pure
  Template + Design → SVG; every piece is a `<path>`, zone pieces carry
  `class="zone" data-zone=…`, unpainted zones `#ebe7df`, all text escaped),
  `src/demo.rs` (original palette of 14 colors; single/two tone leash and two
  tone collar), `main.rs` writes `demo/*.svg`. 19 tests, clippy clean.
  Coordinates are `u32` in template units (exact bounds checks, simple forms).
- The shared Claude conversation Katiana used before (manual approach) could
  not be fetched (claude.ai share pages render client-side); ask her to paste
  it if its details matter.
