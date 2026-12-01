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
- **Milestone names: M#letter only** (M5a, M5b, M5c…). If a step needs
  splitting, take the next letter; never "M5a-1" or "M4g-2" style
  (Katiana, 2026-12-01).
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
- **Swatch = name + hex + availability, with an optional photo** of the real
  material (texture, and to set the hex from the real thing).
- **Palettes:** swatches belong to a named palette; each zone offers one
  palette ("Biothane" for straps, "Hardware finish" for clip/D-ring/rivets).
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
- **Roadmap reshaped (2026-11-20, agreed with Katiana)** after the lessons
  below: palettes/availability in M2, real-material photo sets a swatch's
  color in M3, side-by-side comparison moved up to M6, hardware photos M7.
- **M2 done:** model additions: `PaletteId/SwatchId/TemplateId`, `Saved<I, T>
  { id, item }` (models carry no ids), `Availability`, `Palette`,
  `Zone { name, palette }`, `problems(&palettes)` adds `UnknownPalette`;
  `Design::paint` → `NotOffered` / `OutOfStock`. `migrations/0001` (5 STRICT
  tables: palettes, swatches, templates, zones, pieces; shapes share pieces
  columns with a per-shape CHECK; zone XOR fixed_hex; two-column FK so a
  piece only uses its own template's zones; hex GLOB; NOCASE unique names).
  `src/db.rs` `Repository` (connect/in_memory/has_data; palettes create with
  swatches/get/list/rename/delete (InUse when a zone offers it); swatches
  list/add (appended)/update/delete, ids kept; templates create/get/list/
  update (replaces zones + pieces in a tx; pieces deleted before zones)/delete
  (cascade)). DbError adds `Duplicate` and `Invalid` (maker wording, reusing
  TemplateProblem messages). `demo::seed`; main opens `visualizer.db`
  (`DATABASE_URL`), seeds a new db only, draws `demo/*.svg`. Demo: Biothane
  (15, Berry limited, Rose out of stock) + Hardware finish (Silver, Brass,
  Black); Hardware zone on all templates. 33 tests, clippy + fmt clean.
- **M3 split** (Katiana said "proceed"; the photo-code question waits for M3b):
  M3a web + palette/color pages, M3b material photo sets a color.
- **M3a done:** Axum 0.8 + Askama 0.14 + Pico (copied from Munchiko's
  `static/`), port **3001** (`ADDRESS`; Munchiko uses 3000). `src/web/`:
  `mod.rs` (router, `reject_cross_site`, `AppError` NotFound/Internal,
  `render(status, page)`), `forms.rs` (`FormData`, `ColorFields`
  from_form/from_swatch/to_swatch (all problems)/availability_choices; pure
  + tests), `home.rs` (template cards: SVG via `|safe`, zone chips,
  problems), `palettes.rs` (`ChipView`, `PaletteSummary`, `used_by`;
  /palettes list+create, /palettes/{id} show/rename/delete (409 + names when
  in use)/colors add, /colors/{id} edit/update/delete; DB Duplicate/Invalid →
  422 form message via `form_problem`). UI says "color", code says "swatch".
  `Repository::get_swatch` (with its PaletteId). `DbError::Duplicate` Display
  is now a sentence ("There's already a color called \"x\"."). `Design::starter`
  (zones sharing a palette take its orderable colors in turn, wrapping).
  No JS: `<input type="color">`. 53 tests. Checked in headless Chrome
  (desktop + 375px via iframes: headless Chrome won't make a window narrower
  than ~500px, so a narrow --window-size screenshot looks cut off; it isn't).
  Gotcha: text typed in a template isn't escaped ("Can't"), values are
  (`&#39;`, `&#34;`, `&#60;`).
- **Photo code: COPIED from Munchiko, not shared (Katiana's choice,
  2026-11-20).** Every copied file starts with a provenance note (path,
  commit `8d76435`, why copied, every change). Keep copies diff-able: don't
  reformat or refactor them; put this project's logic in its own files.
  Extract a shared crate only if a third project needs it (rule of three).
  Copied: `src/photos/{mod,convert,process}.rs` (mod.rs: `Photo.swatch:
  SwatchId` instead of owner, no serde derive, doc fixes; convert/process
  unchanged), `src/photo_colors.rs` (= Munchiko `palette.rs`, `Swatch` →
  `MainColor`, `swatches` → `colors`). Copies are rustfmt-stable.
- **M3b done (M3 complete):** migration 0002 `photos` (AUTOINCREMENT,
  `swatch_id` NOT NULL UNIQUE → one photo per swatch, CASCADE). `models::
  {PhotoId, Photo}`. Repository: `replace_photo` (tx; returns new + replaced
  for file cleanup), `get_photo`, `photo_of`, `photos_in_palette`,
  `delete_photo`. `src/material.rs` (ours, pure): `colors(image)` = main
  colors of the middle 60%×60% (`MIDDLE`), ≤4 (`MAX_COLORS`). `web/photos.rs`
  (adapts Munchiko's prepare/on_cpu/serving): POST /colors/{id}/photo
  (multipart, body limit 16 MB; empty → "Choose a photo first."; problems
  re-show the color page 422/413), /colors/{id}/photo/delete, /colors/{id}
  /shade (hex only; malformed → `AppError::BadRequest` 400; redirect
  `?shade=set#photo`), GET /photos/{id}[/thumb] (nosniff, immutable cache).
  `found_colors` decodes the thumbnail per page view. Deleting a color or
  palette lists photos first, deletes, then removes files (`remove_files`
  only logs failures). `AppState::new(db, PhotoStore)` + `converter`
  (main: `PhotoConverter::system()`, `PHOTOS_DIR` default `photos/`,
  gitignored). Palette page shows thumbnails. Still no JS. Deps: image 0.25,
  tempfile, axum multipart, tokio fs/process/time; dev profile opt-level 2
  for deps. 91 tests. **Verified in headless Firefox** (no staged update):
  stdlib Marionette client in the scratchpad (`ff/marionette.py`), a
  generated strip photo converted to HEIC with `sips`, uploaded via the real
  form → saved as JPEG, "purple · 56%" found first, clicked → "✓ Color set".
  macOS has no `timeout` command (again).
- **M4 plan (Katiana's answers, 2026-11-23):** live preview via a small
  script that posts the form to a Rust endpoint returning SVG + problems
  (Preview button without JS); ONE table/form for all pieces (rows: label,
  shape, x, y, w/h or r, side, fill = part or fixed hex), up/down to reorder,
  saved whole (fits `update_template` replacing zones + pieces); new
  template offers ALL of: blank canvas, leash or collar starter shapes
  (generated in Rust, shared with demo.rs), duplicate an existing template;
  saving with problems is allowed (draft): problems listed on the page, and
  customers (M5) only see templates with no problems. Split: M4a template
  pages + parts (zones), M4b pieces table + Preview button, M4c live preview
  JS (check in Firefox) + helpers (e.g. click a shape → its row). Check in
  after each. Long-form trade-off: Katiana chose "build the long form,
  refine later"; reasoning, cheap M4b measures and revisit triggers are in
  DESIGN.md "Template editor: one form for all pieces".
- **M4a done:** `src/starters.rs` (pure: `Starter::{Blank, LeashSingle,
  LeashTwoTone, CollarTwoTone}` with key/from_key/label/`build(name,
  strap_palette, hardware_palette, size)`; demo.rs's templates now come from
  it, identical to before). `src/editing.rs` (pure: `PartRow { original,
  name, palette, remove }`, `PartRow::of`, `pieces_using`, `apply_parts` →
  new template or all problems; renames follow into pieces, swaps work,
  removing a used part refused naming its shapes). forms.rs: `checked`,
  `part_rows` (numbered fields `part_*_{i}` + `part_count`, capped at 500),
  `OptionView::list`, `size(text, what)` 1..=5000. `web/templates.rs`
  (replaces home.rs; `/` → 303 /templates): list (cards + "Draft · N to
  fix"), new (blank w/h, starters with strap/hardware palette selects
  defaulted by `default_palettes`, copy via `?from=ID`), editor page
  (preview, problems or "✓ Ready", settings form, parts table with empty add
  row, read-only shapes list via `describe_shape`, Duplicate, Delete),
  POST settings/parts/delete. Shared `templates/preview.html`. Parts rows
  stack as cards under 600px. 113 tests; checked in headless Chrome (no JS).
- **M4b done:** `editing.rs` adds `PieceRow` (all fields as typed;
  `is_new` add row; `of`, `blank`, `is_circle`, `has_side`), `SHAPES`/`SIDES`
  keys = DB words, `FIXED`/`part_fill` ("part:Strap"), `rows_for_page`,
  `move_row("up:3")`, `apply_pieces` (refuses only unsaveable: bad number
  0..=MAX_SIZE, no label, bad side/shape/hex, unknown part; drafts OK).
  `MAX_SIZE` moved to editing.rs (re-exported by forms). `FormData::
  piece_rows` (`piece_{field}_{i}`, `piece_count`, `piece_new_i`,
  `piece_remove_i`). POST `/templates/{id}/shapes`: only `action=save` saves
  (→ `#shapes`); Preview / `move=` re-show the page drawn from unsaved rows
  ("Preview: not saved yet", 200; errors 422). Off-screen first submit
  button so Enter saves; arrows use `formaction …#piece-N`. Editor layout:
  sticky preview column left, settings/parts/shapes right. `describe_shape`
  removed. 124 tests. **Checked in headless Firefox** (Enter saves, arrow
  lands on row, preview, sticky, 375px via iframe: Firefox headless also
  won't go below 500px wide). Stylesheet is compiled in: restart the
  server after CSS changes.
- **M4c done (M4 complete):** `static/editor.js` (first JS; served from
  `/static/editor.js`, include_str; ~100 lines, no rules): debounced POST of
  the shapes form to `/templates/{id}/shapes/preview` → `LivePanel` partial
  `templates/template_live.html` (parts `#live-status`, `#live-drawing`
  `data-rows`, `#live-problems`, each `data-live`; reply without drawing when
  rows can't be drawn → page keeps last drawing); greying via `data-uses`
  on options (from `editing::SHAPES: [RowChoice {value,label,uses}]`,
  `FIXED_USES`) + `data-field` on boxes; `PieceRow::uses(field)` replaced
  is_circle/has_side; click a shape → row (`render` adds `data-piece="i"`;
  `editing::row_of_each_piece`), focused row outlines its shape (`.picked`).
  Unsaved banner now = rows differ from saved. EditPage has `draft` (saved
  template) + `live`. base.html has `{% block scripts %}`. 132 tests.
  **Checked in headless Firefox** (`ff/m4c.py`): live redraw, greying,
  click → row, Save; note WebDriver ElementClear fires no `input` event, use
  Backspace keys to test emptying a box.
- **Fixes after Katiana's first real use (2026-11-23):** she couldn't add
  shapes to a copied template (nothing saved) and the parts table was
  squeezed unreadable. Now: no blank add row (`is_new`, `rows_for_page`,
  `blank` removed); `action=add` → `editing::add_row` / `PieceRow::
  new_shape(template, n)` ("Shape N", 40×40 centred, first part), page
  returns at `#piece-N` and editor.js focuses that row (outlines it);
  Save button inside the "Not saved yet" note (`form="shapes-form"`);
  `beforeunload` asks when `#live-status .unsaved` exists (Firefox
  automation forces `dom.disable_beforeunload`; test by dispatching the
  event). Parts are wrapping labelled rows (`ol.part-rows`), no table.
  133 tests. Lesson: walk through a real task in the browser, not just
  per-feature checks.
- **M4d done (drag and drop; Katiana chose hand-written over Fabric.js,
  2026-11-23, after showing her ShapeKit repo which uses Fabric 5.3):**
  editor.js sections: select (click shape / focus row; outline + resize
  handle in an SVG `g.overlay`, canvas edge `g.edge`), drag to move
  (transform while dragging, write x/y on release), handle resize (dashed
  box, write w/h or r), arrow nudge (Shift 10), Delete ticks Remove,
  Cmd+Z undo (form snapshots; reset by page reloads), Cmd+C/V presses the
  row's ⧉ (`duplicate=i` → `editing::duplicate_row`, +10 offset, "X copy"),
  "Bigger drawing" toggle (localStorage `editor-big`). Writes clamp to the
  boxes' min/max. Drawing svg `height: auto; max-height` (keeps proportions).
  135 tests. Firefox walkthrough `ff/m4d.py` (WebDriver PerformActions for
  pointer/keys; Meta = \ue03d).
- **M4e/M4f plan (Katiana, 2026-11-23): modular, width-driven templates.**
  "Move as one" mainly; a component tray; sizes from standard biothane
  widths instead of pixel resizing. Components stay LIVE (change the
  template width → every component redraws). Widths 3/8", 1/2", 5/8",
  3/4", 1", 1.5" (template units = mm; lengths are drawing lengths).
  Parts stay color-only; components (groups) are the "move as one" unit.
  Fi collar structure (from maker diagrams she shared; structure only, no
  copying): Strap A (buckle/D-ring side) + Strap B (tail) joined through
  the Fi module (fixed black); Fi keeper A/B (clipped corners, 2 rivets)
  either side; mount "in-line" or "on top"; strapkeeper (classic only);
  nameplate (rounded/clipped plate, 2 rivets; engraving text later);
  classic buckle + tail holes, or quick-release (halves at both ends).
  Steps: M4e-1 new shapes (rounded rect, clipped corners, ring/outline);
  M4e-2 widths + components (pure Rust), starters rebuilt incl. Fi
  classic/quick-release; M4e-3 storage + editor shows components; M4f
  tray, drag to place, move as one, snap along the strap, width select,
  Ungroup; then M5.
- **M4e-1 done:** `Shape::{RoundedRect {x,y,w,h,r}, Clipped {x,y,w,h,cut}}`
  (corner clamped to half the shorter side in `render::path_data`);
  `Piece.ring: Option<u32>` (+ `Piece::new`, `.ring(t)`), drawn as
  `fill="none" stroke=color stroke-width=t` over a `class="ring-edge"`
  dark line (t+2, `pointer-events="none"`, not numbered). Migration 0003
  rebuilds `pieces` (new shape CHECKs, `ring > 0` column; corner size in
  `r`). Editor: SHAPES has rounded_rect/clipped (use `x y w h r`), a Ring
  box per row (empty = filled). Checked: migration on a backup of the real
  db (34 pieces identical), shapes drawn in Firefox. 138 tests.
- **M4e-2 done:** `src/components.rs` (pure): `StrapWidth` (6 widths,
  key "5/8", `mm()`, label "5/8\" (16 mm)"), `Axis`, `StrapEnd`, `Half`,
  `Component` {Strap{length,end,split,part,part_b}, ClassicBuckle,
  QuickRelease, DRing, Keeper, Nameplate, TipOverlay, FiMount, Rivet,
  HoleRow, Clip, Handle}, `Placed {label, at, component}` (at = distance
  along the strap), `Build {width, axis, components}` with `draw()` →
  (pieces, canvas w, h; `MARGIN` 12; edges rounded so neighbours meet),
  `parts()` (Material Strap/Hardware), `template(name, strap_pal, hw_pal)`.
  Ready builds: classic_collar, fi_classic_collar, fi_quick_release_collar,
  leash_with_handle. `Starter` gained those 4 (`uses_width`), `build(...,
  width)`; New page has a strap width select (`strap_width`, "Choose a
  strap width."). demo: 7 examples (old 3 first, ids 1–3; new 4–7; tests'
  `NEXT_ID = 8`). Template cards' drawings keep proportions. Components are
  BAKED into pieces until M4e-3 stores builds. 147 tests.
- **M4e-3 done (Katiana: replace the original examples with built ones):**
  `Template.build: Option<Build>` + `pieces` (custom, drawn on top);
  `Template::drawn_pieces()`, `built_count()`; `Shape::moved`. `Build`
  gained `origin` (strap start on canvas), `new`, `fit()`,
  `pieces()`/`pieces_by_component()`, `using(zone)`, `off_the_strap()`,
  `keep_on_strap()` (called in `template()` and `change_width`);
  `components::change_width(template, w)`. `Component::Strap { length, end,
  part, split: Option<Split {at, part}> }`; QuickRelease field is
  `hardware`; `kind_label`, `parts`, `part_names_mut`. Ready builds:
  `leash(w, two_tone)`, `classic_collar(w, two_tone)`, fi_classic_collar,
  fi_quick_release_collar. Starters: Blank + 6 built (all `uses_width`
  but Blank). demo: 6 built examples (ids 1–6). `TemplateProblem::
  OffTheStrap`. Migration 0004 (`builds`, `components`). db: sql_text! for
  StrapWidth/Axis/StrapEnd/Half; ComponentRow/ComponentColumns. render:
  `data-component="k"` on built shapes. editing: renames into components;
  removal message "can't be removed while these use it: …". Web: POST
  `/templates/{id}/width` (BadRequest if not a std width or no build),
  "Strap and components" section, "Custom shapes" header, `data-rows`
  "-1" for built shapes (JS ignores them). Tests: `src/fixtures.rs`
  (`leash()`, `collar()`, test-only); web `setup()` adds the hand-drawn
  leash as `HAND_DRAWN = 7`, `NEXT_ID = 8`. Her real db: still at migration
  2 until she restarts; 0003+0004 checked on a backup. Her old templates
  (made before) stay hand-drawn. 153 tests.

- **M4f split (2026-11-30):** M4f-1 tray + editable component rows; M4f-2
  drag along the strap (move as one, snap), Ungroup.
- **M4f-1 done:** `src/component_rows.rs` (pure): `KINDS` (key/label/uses/
  in_tray; quick release as `quick_release_start/_end`), `STRAP_ENDS`,
  `MAX_HOLES` 30, `ComponentRow` (all strings: kind label at length end split
  part part_b hardware hex count remove; `of(build)`, `uses(field)`),
  `add_component` (tray; placed by kind, strap's part, hardware part or
  fixed `#a8a9ad`, unique "Keeper 2"), `apply_components`, `apply_drawing`
  (components then pieces, all problems). ONE drawing form: component inputs
  carry `form="shapes-form"`; `comp_{field}_{i}`, `comp_rows`,
  `add_component=kind`; `FormData::component_rows()` is None without
  `comp_rows` (components untouched). Buttons say "Save drawing". Width
  select stays its own form. editor.js `onForm` listens on document
  (`event.target.form === form`), undo covers `comp_*`, lands on `#comp-N`.
  Read-only components table gone. 167 tests. Checked in headless Firefox
  (new `ff/marionette.py` + `ff/m4f.py` in the scratchpad; Firefox types at
  the START of a number box, so clear it first).

- **M4f-2 done (M4f complete):** `Build::snap_points()` ((component, at):
  every component's at + strap split and end). `component_rows::
  row_of_each_component`, `ungroup(template, comps, pieces, i)` (strap
  refused; shapes from the unsaved form appended as `PieceRow::from_piece`,
  now pub). Drawing (`DrawnBuild`): `data-axis/origin/components/snap` on
  `#live-drawing`. POST shapes `ungroup=i` (→ `#piece-N`). editor.js §8:
  `selectedComponent`, `startComponentDrag`/`moveComponent` (translate
  along axis), `snapped` (8 px reach else STEP 5), `drawGuide`, `writeAt`,
  `componentKey` (arrows along axis, Delete). Snapping: both (Katiana).
  171 tests. Firefox walkthrough `ff/m4f2.py` (pointer actions). Next: M5.

- **After M4f (Katiana, 2026-11-30):** live panel order is now drawing →
  `#live-status` → `#live-zones` (part colors, inlined from preview.html)
  → `#live-problems`, so the note never moves the drawing.
  `components::start_build(template, width, axis, length, part, palette)`
  + `default_strap_length`; POST `/templates/{id}/strap` (BadRequest for
  bad selects or an already built template; length errors 422 via
  `Kept.strap`); `StrapStartView` "Start with a strap" form when there's no
  build. 173 tests; Firefox checked (`ff/blank.py`). She asked how to change
  part colors: the editor shows example colors only; trying colors is M5.
- **Tray on every template (2026-11-30):** her old templates (1–6 in her
  db, made before components) showed only "Start with a strap" and she read
  that as "components missing". The start form now has the tray too:
  `add_component=kind` on POST /strap starts the strap and adds the
  component in one save (→ `#comp-1`). 174 tests.

- **M4g plan (Katiana, 2026-11-30): templates use ONLY components; makers
  design their own components from shapes.** Her answers: own designs
  SCALE with the strap (drawn at one width, k = width/design width);
  existing shape-only templates are REBUILT AS NEW COPIES next to the
  originals (she deletes the old ones; her triangle "Fi Kepper" becomes a
  custom component); "Custom shapes" leave templates and Ungroup becomes
  "Copy into my own component"; all BEFORE M5. Steps: M4g-1 component
  designs (pages, storage, editor), M4g-2 designs in the tray (slot → part),
  M4g-3 rebuild her templates + remove custom shapes from templates. Known
  limit: one strap per template (a harness later needs several).

- **M4g-1 done:** migration 0005 `component_designs (template_id PK →
  templates, strap_width)`: a design IS a template (zones = color slots,
  pieces = shapes, canvas centre = anchor on the strap's middle line).
  db: `insert_template` (shared), `create_design`, `design_width` (None =
  template), `set_design_width`, `list_designs`; `load_templates(only,
  designs: Option<bool>)`, `list_templates` excludes designs; duplicate
  names say "template or component". `src/designs.rs` (pure): `anchor`,
  `new_design` (10w×5w, slot "Main", keeper-sized shape), `reference_svg`,
  `with_underlay`. Web: `web/designs.rs` (/components list+create,
  /components/{id}/width), editor reused via `place_of(state, id)` →
  `base` URL + design width (EditPage `base`, `design`; Drawing `ready`
  text, reference underlay); /components/{id}/{settings,parts,shapes,
  shapes/preview,delete} → templates handlers; /strap refuses designs.
  Nav "Components". 177 tests. Checked on a copy of her db + Firefox
  (`ff/design.py`).

- **M4g-2 done:** `components::CustomDesign {name, drawn_at, drawing:
  Box<Template>}` (`slots()`), `Component::Custom {design, slots: Vec<(slot,
  part)>}`, `Pen::custom` (scale k, anchor, transpose + `turn` side for
  vertical). Migration 0006 (components rebuilt: kind 'custom', design_id
  FK, CHECK design_id ⇔ custom; `component_slots`). db: ComponentRow has
  id/design_id; `custom_designs()` (Box::pin, only when a LOADED template's
  component needs it), `list_custom_designs`, `templates_using_design`;
  delete maps FK → InUse "component design". component_rows: KINDS has
  "custom" (uses "slots", not in tray), `DESIGN_PREFIX` "design:",
  `ComponentRow.design/slots`, `new_custom` (slot defaults), apply/add/
  ungroup/apply_drawing take `designs: &[CustomDesign]`. Form:
  `comp_design_i`, `comp_slots_i`, `comp_slot_i_j`, `comp_slotpart_i_j`.
  Tray (String pairs) lists designs; delete design in use → 409 naming
  templates (`Kept.delete`). `fixtures::triangle_design()`. 181 tests.
  Lesson: rebuild before starting the test server (a stale binary crashed).

- **M4g-3 done (M4g complete):** `designs::from_component(template, i,
  name)` (draw alone far away to measure reach, then with anchor at the
  centre; parts → slots with palettes; labels lose "X · "); `ungroup`
  removed; POST shapes `copy_component=i` → `copy_component()` +
  `free_name()` ("X copy", "X copy 2"), page re-shown with `copied` notice
  (EditPage `copied`, `own_shapes`). Templates: shapes section only for
  designs or OLD shapes ("Old shapes", no add/⧉; server 400 if a template
  gains rows/add/duplicate); otherwise a hidden empty `#shapes-form`;
  drawing-form errors shown in the components section; visible "Save
  drawing" there; template saves redirect `#components`. Shape-editor web
  tests now use `drawn_design()` (the fixture leash as a design). Her db:
  backed up to `visualizer.db.before-m4g3`, migrated to 6, copies 8, 9, 10,
  12 + design 11 "Fi Kepper" (made via forms, scratchpad `convert.py`).
  181 tests. Next: M5 (customer view).

- **Hole-on-the-tip fix (2026-12-01):** `Build::overhangs` measures "on the
  strap" against the straight part only (length minus the point, w×0.9, or
  the rounded end, w/2), so `keep_on_strap` slides holes off a pointed tip.
  Her collars 10 and 12 re-saved via POST /width (same width) to slide
  theirs. 182 tests.

- **M5 split (Katiana, 2026-12-01):** M5a customer page (no JS), M5b script
  so taps don't reload + phone check, M5c tap-to-color on the editor's
  drawing too (her choice).
- **M5a done:** `src/trying.rs` (pure): `Trial {picked: Option<(palette,
  color)>, chosen: Vec<(part, color)>}`, `from_query`/`to_pairs`
  (`part:<Part>=Color`, `palette`, `pick`), `pick` (toggle), `tap` (Err in
  customer words: no color yet / "X doesn't come in Y. It comes in: …" /
  out of stock), `design` (starter + choices that still fit), `is_chosen`,
  `is_picked`; `palettes_used`, `ready`. `render::svg_with_links(…, link)`
  wraps zone paths in `<a class="tap" aria-label>`. `web/trying.rs`: GET
  /try (ready templates), /try/{id} (404 for drafts/designs; `tap=` →
  303 clean address or message), own `customer_base.html`, `try_list.html`,
  `try.html`; maker nav "Customer view". Askama escapes `&` in hrefs as
  `&#38;`. 190 tests. Firefox (`ff/try.py`). Copying her db: take
  `-wal`/`-shm` too.

- **M5b done:** `static/try.js` (served `/static/try.js`, include_str):
  intercepts same-product links in `.try`, fetches, swaps `[data-swap]`
  (`#try-svg`, `#try-parts`, `#try-colors`), updates `#try-hint` /
  `#try-message` in place, `pushState` unless refused, popstate re-fetch,
  refocus `[data-focus]` (`color:Palette:Name`, `part:Name`), falls back to
  `location.href`. Phone (<900px): `.try-drawing {display: contents}` +
  sticky opaque `.drawing`. 191 tests. Firefox `ff/try2.py`, `ff/phone.py`
  (iframe hosted on the app's origin). zsh: an unmatched glob aborts the
  command (use explicit files).

- **M5c done (M5 complete):** `Trial::{FORM_PREFIX "try:", from_form,
  to_form, put_down}`; templates.rs: `preview_in(template, palettes,
  design)`, `Drawing::new(…, colors: &Trial)`, `LivePanel.colors: TryView`
  (hidden fields, picked, message, palettes used), `try_colors(trial, form,
  template, palettes)` in the preview endpoint (`try_pick_palette`+
  `try_pick`, `try_drop`, `try_tap`), `KeptPieces.trial`; template_live
  `#live-try[data-picked]` with `<button data-try-palette data-try-color>`.
  editor.js §9: `refresh(extra)`, `painting()`, `showPainting()` (`.editor.
  painting` crosshair, clears selection), pointerdown paints when painting,
  Esc → `try_drop`. 193 tests. Firefox `ff/m5c.py`.

- **New parts from component rows (Katiana, 2026-12-01: "the two sides of
  the Fi mount need their own colors"):** `component_rows::NEW_PART`
  ("new:Name") in a part select makes that part on save (strap's palette;
  reused if it exists, made once if asked twice; empty name refused);
  `own_part(template, name)`. Tray Fi mount keepers default to "Fi keeper
  A"/"Fi keeper B" (existing or new). `part_options(template, chosen,
  suggested)` offers "New part “X”" (Fi keeper A/B, "Strap B" for a
  strap's second part, else the row's label; slots "label" or "label
  slot"). 195 tests.

## Lessons from the manual approach (Katiana's earlier chat, pasted 2026-11-20)
She was choosing a custom collar order from a small biothane brand by asking
Claude to recolor the brand's product photos with colors from its chart.
What that showed (these drive the roadmap; nothing here is built yet):
- **Products have 2–4 colored parts:** strap + tabs (slip collar); backing +
  top strap + nameplate (+ tabs) on layered collars. The zone model already
  allows any number of zones.
- **"Which color goes where" was ambiguous** every time ("marionberry with
  magenta": strap or accents?). Tap-a-part removes this, and the summary
  must name each part with its color.
- **Chart swatches lie.** Real material looked different from the color
  chart (Marionberry bluer and more vivid; Pastel Peach much paler and less
  pink). Photos of real material were the better source. So a swatch's photo
  should be able to set its hex (Munchiko's palette-from-photo code), and
  the UI should note that screen colors are approximate.
- **Comparing combos side by side** was the main reason for each request.
- **Hardware finish matters** (brass / silver / black) and changes the
  picture; she picked the product photo by its hardware. A part that offers
  only some choices (hardware finishes) is likely a zone with an allowed list.
- **Availability:** some colors are limited stock (Gold); swatches need a flag.
- **Nameplates have engraving** (a pet's name); text on a piece could come later.
- **Photo recoloring is realistic but messy** (glare, shadows, specks at edges,
  can't change hardware). Templates trade realism for clean, instant, exact
  results; texture photos on swatches bring some realism back.
