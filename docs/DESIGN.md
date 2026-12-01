# Design notes

The decisions behind the Dog Accessory Visualizer, the alternatives
considered, and what each choice costs. For what the app does, see the
[README](../README.md). This file grows with each milestone.

## The problem

Makers of custom biothane leashes and collars sell dozens of colors and
several styles (single color, two tone, different hardware). Customers
struggle to picture a combination. One existing answer is a Canva file:
copy a color swatch, paste it on the leash's page, drag it onto the part of
the leash. It works, but it takes many fiddly steps, behaves differently on
phones and desktops, and every new style means editing the Canva file.

So two jobs, for two people:
- **Maker:** describe a product's shape once, and the colors on offer.
- **Customer:** try combinations quickly, and end up with a clear order note
  ("Strap: Juniper, Tip: Lilac").

## The model: zones, pieces, designs

**Decision: separate *what gets colored* (zones) from *what gets drawn* (pieces).**
A template has a list of zones ("Strap", "Tip", "Keeper") and a list of
pieces (shapes). Each piece is filled either by a zone or by a fixed color.

- A two tone collar's strap and its pointed end are two shapes but one zone,
  so they can never be colored differently by mistake.
- Rivets, holes and hardware are fixed pieces: drawn, but not tappable.
- "Single color" and "two tone" aren't special cases or separate code paths,
  just a template with one zone or two.
- A customer's design is a small map zone → swatch, which is also the order note.

*Alternative considered:* color each shape directly. Simpler at first, but
then matching shapes need syncing, and the customer sees a list of geometry
("Rect 3") instead of product parts.

## Shapes: a small fixed set, drawn as SVG paths

Rectangle, rectangle with one rounded end (the overlay tip on two tone
biothane), triangle (pointed ends, chevrons) and circle (rivets, holes)
cover leashes and collars. Each is described by whole-number box coordinates
the maker can type into a form.

**Decision: render everything as SVG `<path>` elements from pure Rust.**
- SVG scales cleanly from phone to desktop and each piece is its own element,
  so a tap knows exactly which zone it hit (`data-zone="Tip"`).
- One element type means one way to outline, highlight and label pieces;
  the geometry is a single function (`render::path_data`) with exact tests.
- The same function will draw the maker's live preview and the customer's
  view, so they can't disagree.

*Alternatives:* a `<canvas>` drawing (needs hit-testing in JS, against the
"logic stays in Rust" rule); layering transparent PNGs per color (what the
Canva file does; every new color or style needs new images).

**More shapes and rings (M4e-1).** Fi-compatible collars (from diagrams
Katiana shared) need a rounded rectangle (nameplate, strapkeeper, the Fi
module), a rectangle with clipped 45° corners (the keepers that hold the Fi
tracker), and rings: D-rings, buckle frames and O-rings are outlines, not
filled shapes.
- The two new shapes store their corner size in the existing `r` column
  (corner radius, or how far corners are cut); a corner over half the
  shorter side is drawn as half of it, so any number draws something sane.
- **A ring is a property of a piece, not a shape** (`Piece::ring`, a
  thickness): a D-ring is a rounded end drawn as a ring, a buckle frame a
  rounded rectangle, an O-ring a circle. It's drawn as a thick line in its
  color over a slightly thicker dark line (so light colors keep an edge
  like every other piece); the dark line ignores clicks and taps.
- Migration 0003 rebuilds the `pieces` table, since SQLite can't change a
  CHECK rule in place (create, copy, drop, rename). It was run on a backup
  of the real database first: all 34 pieces came through identical.

## Validation that talks to the maker

`Template::problems()` returns *every* problem at once, worded for the
maker ("\"Tip\" is too short for its rounded end"), not the first error
code. A form can then show them all together, as Munchiko's forms do.
Checked: name, canvas size, zones present and unique (ignoring case),
every piece's zone exists, every zone is used, shapes have size and stay on
the canvas, rounded ends have room for their half circle.

## Palettes, hardware and availability

Before building storage, I reviewed how I'd been doing this by hand:
asking an AI chat to recolor a brand's product photos with colors from its
chart. Four lessons changed the model:

- **Hardware finish is a choice too** (brass, silver, black), but only from
  metals. So swatches live in named **palettes**, and each zone offers one
  palette. The clip, D-ring and rivets share a "Hardware" zone; strap zones
  offer "Biothane". *Alternative:* a list of allowed colors per zone. More
  flexible, but every template would repeat the same lists.
- **Some colors are limited or sold out.** Swatches carry an availability;
  out of stock colors can't be painted, limited ones are flagged in the
  summary rather than refused (the customer can still decide).
- **Printed charts don't match the real material** (one purple looked much
  bluer in person). Coming in M3: a photo of the real material can set a
  swatch's color.
- **"Which color goes where?"** was ambiguous in every text request. Tapping
  a part removes the question; the summary names each part.

## Storage: SQLite with migrations, rules in the schema

Same approach as Munchiko Calendar: one SQLite file, numbered migrations
embedded in the binary, STRICT tables, and a `Repository` that is the only
code that knows SQL. Tests run every query against in-memory SQLite.

- **Shapes share one `pieces` table** with nullable columns (`w`, `h`, `r`,
  `side`) and a CHECK that each shape fills exactly its own. *Alternative:* a
  table per shape. Cleaner columns, but loading a template would need four
  queries and a merge, and reordering pieces across tables gets awkward.
- **A piece is a zone or a fixed color, never both** (CHECK).
- **A piece can only use a zone of its own template:** a two-column foreign
  key `(zone_id, template_id) → zones (id, template_id)`. A one-column key
  would happily accept a zone from another template.
- **Colors are checked by pattern** (`GLOB '#[0-9a-f]…'`), so anything read
  back is safe to put in an SVG attribute.
- **Names ignore case** (`COLLATE NOCASE` + UNIQUE), matching how the app
  compares them: "Tip" and "tip" can't both exist.
- **Saving a template replaces its zones and pieces** in one transaction.
  Always consistent and simple; the cost is new row ids on every save, so
  nothing may point at a zone or piece by id. Swatches, by contrast, are
  edited one by one so they keep their ids (photos will attach to them).
- **Friendly errors:** problems that would surface as raw database errors
  (an unknown palette, a duplicate name, a palette still in use) are
  reported in the maker's words, reusing the template checks' messages.
- Sizes of 0 are allowed in the database on purpose: the template checks
  explain that problem in words, which a CHECK failure can't.

## Web: server-rendered pages, JavaScript only on top

Same approach as Munchiko Calendar: Axum serves HTML rendered by Askama
templates (compiled into Rust, so a template typo is a build error), with
Pico CSS for a clean default look. Forms follow Post/Redirect/Get; a mistake
re-shows the form with the input kept, every problem listed, and status 422.

- **The color picker is the browser's own `<input type="color">`.** It
  always sends `#rrggbb`, works on phones, and needs no script. Rust still
  checks it (`Hex::parse`), since anyone can send any form.
- **The SVG drawings are included in the page unescaped** (`|safe`), which is
  normally a red flag. It's safe here because `render::svg` escapes every
  name itself, and a test feeds it `<script>`-style names to prove it.
- **Cross-site form check:** the app only listens on 127.0.0.1, but a web
  page you visit could still make your browser post to it. Browsers label
  where a request came from (`Sec-Fetch-Site`, `Origin`); changes from
  anywhere but our own pages get 403.
- **Deleting a palette in use** hides the button and names the templates
  that offer it, instead of failing; a forced request still gets 409.
- **Preview colors** (`Design::starter`): parts sharing a palette take its
  orderable colors in turn. The first version gave every part the first
  color, which made a two tone leash look single color, the very thing the
  preview exists to show.
- Port 3001, so it runs next to Munchiko Calendar (3000).

## Photos: copied, not shared

M3b needed what Munchiko Calendar already had and tested: recognising photo
uploads by their bytes, converting iPhone HEIC and AVIF photos (macOS
`sips`), thumbnails, and finding a photo's main colors (CIE Lab, no
k-means). About 1,260 lines with 22 tests.

**Decision: copy the files, don't share a library.**

| | Copy (chosen) | Shared library |
|---|---|---|
| Effort now | Copy, change a few lines | New crate, generic interface, refactor Munchiko |
| Each repo builds on its own | Yes | Only with a third repo or git dependency |
| Risk to Munchiko (v1.0, real data) | None | A refactor of a finished app |
| A fix reaches both | By hand | Automatically |

With only two users of the code, the shape a shared interface should take
isn't known yet (Munchiko's photos have four kinds of owner; here a swatch
has one photo). The usual rule of thumb is the "rule of three": duplicate
once, extract when a third use appears.

To keep the copies honest:
- **Every copied file starts with a note:** where it came from (path and
  commit `8d76435`), why it was copied, and *every* change made.
- **Changes are kept tiny** so the files can be compared with `diff`:
  `photos/convert.rs` and `photos/process.rs` are unchanged;
  `photos/mod.rs` changes one type (a photo belongs to a swatch) and drops
  an unused serde derive; `palette.rs` became `photo_colors.rs` with its
  `Swatch` type renamed `MainColor`, because "palette" and "swatch" already
  mean *colors for sale* here, and one word with two meanings is a bug
  waiting to happen.
- **This project's own photo logic lives in its own files** (`material.rs`,
  `web/photos.rs`), never mixed into the copies.
- `web/photos.rs` adapts a few functions from Munchiko's (upload prep,
  serving); its header names them.

## Material photos: colors from the middle

The lesson from the manual approach was that printed color cards don't
match the material. So a color can have a photo of the real thing, and the
color can be taken from it.

- **Only the middle of the photo is measured** (`material::MIDDLE`, 60% of
  the width and height). A photo of a strap usually has a table or hand
  around it; measured whole, the table can win. The page asks the maker to
  fill the frame. *Alternative:* let the maker draw a box on the photo.
  More precise, but needs JavaScript; the macOS/Firefox color panel's own
  eyedropper covers "this exact spot" for now.
- **The photo suggests, the maker decides.** Up to four colors are offered
  with their share ("purple · 56%"); pressing one sets the swatch's color.
  Nothing changes on its own. Lighting still matters, so the page says
  "photograph it in daylight".
- **Still no JavaScript:** uploads are a plain multipart form, and each
  found color is a submit button carrying its hex.
- **One photo per color**, replaced by a new upload (UNIQUE in the schema).
  Several photos in different light could come later.
- **Photo ids are never reused** (AUTOINCREMENT), because browsers cache
  `/photos/7` forever; a reused id would show the old picture.
- **The database never touches files, and files never touch the database.**
  Deleting a color or palette notes its photos first, deletes the records,
  then removes the files. A file that can't be removed is only logged (a
  stray file is harmless; a record pointing at nothing isn't).
- Tested end to end in headless Firefox: a real HEIC photo through the real
  form, converted by `sips`, colors found, one clicked.

## Template editor: one form for all pieces (decided for M4)

**Decision: every piece of a template is a row in one table, saved
together.** It's the shape of the data (a template is saved whole, see
"Storage"), the whole template is visible at once to compare positions,
and the live preview (M4c) can redraw from the one form.

**Trade-off: a big template becomes a long form.** Real products so far have
6–9 pieces (about one screen); a layered three-tone collar might reach ~15.

*Alternative considered:* edit one piece at a time, each on its own page or
saved on its own. Shorter screens, but every piece would need its own save,
which needs stable piece ids, which means replacing the simple "saving a
template replaces its zones and pieces" storage from M2. A storage redesign
for a problem not yet seen.

**Decided (2026-11-23): build the long form, refine only if it hurts.**
Cheap measures come with M4b anyway: clear row labels ("Tip overlay ·
rounded end"), narrow number inputs, and the preview beside the table on
wide screens. If it does get long, the fixes stay in the page, with no
storage changes: fold rows into groups by part ("Strap: 2 pieces"), keep the
preview pinned while scrolling, click a shape in the preview to jump to its
row (planned for M4c).

**Revisit when:** a template passes ~20 pieces, editing on a phone is
painful, or jumping from the preview to a row still leaves you hunting.

## Template pages (M4a)

- **Starters and examples are the same code.** `starters.rs` builds a blank
  canvas or a leash/collar starter; `demo.rs` makes the example templates by
  calling it. One place knows how to draw a basic leash, so the examples and
  what a maker starts from can't drift apart.
- **Starters don't assume palette names.** The maker picks which palette
  the strap parts and the hardware offer; the defaults are guessed from the
  names ("hardware" or "metal" for hardware).
- **Parts are edited as one form with a hidden "original name" per row.**
  That tells a rename ("Tip" → "Overlay") apart from removing one part and
  adding another, so the shapes follow a rename. Swapping two names works
  too (tested). Rows are numbered (`part_name_0`) instead of repeated,
  because an unticked checkbox sends nothing, so repeated "remove" boxes
  couldn't be matched to their rows.
- **A part that shapes use can't be removed**; the message names the
  shapes. Removing them silently would leave shapes colored by nothing.
- **Drafts:** anything can be saved; the page lists what to fix, the list
  marks "Draft · 2 to fix", and customers (M5) will only see templates with
  nothing to fix. Shrinking the canvas below the shapes is allowed for the
  same reason: it's listed, not refused.
- `/` now goes to `/templates`; the customer view will get its own address.
- Parts are rows of small labelled boxes that wrap (see "Fixes after
  first real use"); the first version was a table.

## The shapes table (M4b)

- **One row per shape, two lines of small labelled boxes**, instead of a
  wide table: label, shape, side, color, fixed color; then X, Y, Width,
  Height, Radius, the arrows and Remove. Every kind of shape uses the same
  boxes; the ones a shape doesn't use are greyed out (not disabled: disabled
  boxes aren't sent, and keeping them means switching a rectangle to a
  circle and back loses nothing). A circle's unused width and height start
  at its diameter, so a switch starts from something sensible.
- **Only Save saves.** Preview and the ↑/↓ arrows send the same form, and
  the page comes back drawn from the unsaved rows with "Preview: not saved
  yet". That lets a maker try an order or a size without committing to it,
  and it works with no JavaScript. Cost: leaving the page loses an unsaved
  preview (the banner says so).
- **Enter saves.** Pressing Enter in a box presses the form's *first* submit
  button, which would be "move shape 1 down". A save button that's first in
  the form but off screen fixes that (`display: none` wouldn't: browsers
  skip a hidden default button). Checked in Firefox.
- **Arrows land on the moved row:** each arrow posts to
  `…/shapes#piece-N` (`formaction`), so the page comes back scrolled to
  where the shape went, not to the top.
- **What's refused vs. what's a draft:** a box that isn't a number, a
  missing label (problems name shapes by label), an unknown color or a part
  that doesn't exist can't be saved: the form comes back with every problem
  ("Shape 1 ("Clip"): Width must be a whole number from 0 to 5000.").
  A shape past the canvas edge or of zero size saves as a draft and is
  listed under "To fix".
- **No shape ids.** The rows are the list; saving replaces the template's
  pieces (as decided above). Moving and removing are just list operations,
  tested in `editing.rs` without a browser or database.
- **The drawing stays in view** on wide screens (`position: sticky`), so the
  long form doesn't hide it. On a phone it's above the forms, and the
  number boxes share one line.

## Live preview: the script carries, Rust decides (M4c)

The rule for the project is "JS for presentation, logic in Rust". The
editor's one script, `static/editor.js`, keeps to it like this:

- **The server sends HTML, not data.** As the maker types (after a 150 ms
  pause), the script posts the shapes form to
  `POST /templates/{id}/shapes/preview`. Rust reads the rows with the same
  code as Save (`apply_pieces`), draws them with the same renderer, lists
  the same problems, and answers with the right-hand panel rendered by the
  same Askama partial the full page uses (`template_live.html`). The script
  swaps it in. There's no second copy of the drawing or the checks in JS,
  and no JSON format to keep in step.
  *Alternative:* return JSON (SVG + problems) and build the panel in JS.
  That's more code in JS and a second way to render the same panel.
- **Unfinished rows don't flicker.** Emptying a box to retype it makes the
  rows un-drawable for a moment. The reply then has only the reason ("Can't
  draw this yet: …") and no drawing; the script replaces only the parts a
  reply contains (`data-live` + id), so the last drawing stays.
- **Out-of-order replies are ignored** (a counter: only the newest request's
  reply is used). Network or server failure brings the Preview button back.
- **Greying out boxes without knowing the rule.** Which boxes a shape uses
  is one Rust table (`editing::SHAPES`, e.g. circle → `x y r`); the page
  writes it on each option as `data-uses`, and the script greys out the
  boxes not listed. A test checks that `apply_pieces` reads exactly the
  listed boxes for every shape, so the table can't drift from the logic.
- **Click a shape → its row.** The renderer numbers each drawn piece
  (`data-piece`). A removed row draws nothing, so piece 4 may be row 5;
  Rust works out the mapping (`row_of_each_piece`) and puts it on the
  drawing (`data-rows="0 2 3 …"`). The script only looks it up. The same
  mapping outlines the shape of the row being edited.
- **No JavaScript still works:** without the script, the Preview button and
  plain forms do everything (it hides the button only once it's running).
- The script is compiled into the binary like the stylesheets and served
  from `/static/editor.js`; no build step, no framework, ~100 lines.
- The live endpoint is a POST, so the cross-site check covers it too.

## Fixes after first real use (2026-11-23)

Katiana tried the M4 editor on her own data and couldn't add shapes to a
copied template; her database showed nothing had been saved. Three
causes, all design rather than crashes:

- **The "add a shape" row was easy to miss and silently ignored.** It was
  a blank, shaded last row; a row left without a label was skipped (so the
  untouched blank wouldn't count), which also threw away a half-filled row
  without a word. *Fix:* an explicit **+ Add a shape** button that appends
  a complete row ("Shape 10", a 40×40 square in the middle of the canvas,
  colored by the first part), scrolls to it and puts the cursor there,
  which outlines it in the drawing. There's no blank row any more, so
  nothing can be skipped: every row is saved or explained. Like the arrows,
  adding doesn't save.
- **The live preview made unsaved changes look saved.** The drawing
  followed every keystroke, but the only Save was at the bottom of a long
  form. *Fix:* the "Not saved yet" note beside the drawing has its own Save
  button (`form="shapes-form"` lets a button outside a form send it), and
  leaving the page with unsaved shapes asks first (`beforeunload`; the
  script asks the server's note, it doesn't track changes itself).
  Firefox's automation turns that prompt off, so the test fires the event
  by hand and checks the page would ask.
- **The parts table squeezed its boxes unreadably thin** once it moved
  into the right column (M4b) on a mid-size or zoomed window; the phone
  layout only started below 600px of *window* width. *Fix:* parts are now
  wrapping rows of labelled boxes, like shapes, which fit any column width
  without a breakpoint. Checked at 1192px and 900px.

Lesson for the process: the request tests and screenshots checked that
each feature worked, not that a first-time user would find it. Walking
through a real task ("copy the collar, add a keeper") in the browser would
have caught both the hidden row and the far-away Save.

## Drag and drop: a hand-written layer, not Fabric.js (M4d)

Typing coordinates was the hardest part of making a template, so the
drawing can now be edited directly: drag a shape to move it, drag its
corner square to resize it, arrow keys to nudge, Delete, undo, duplicate.

**Decided (with Katiana, 2026-11-23): hand-write it on the Rust-drawn
SVG, borrowing ShapeKit's interaction design but not its library.**
Katiana's ShapeKit (github.com/katianawieser/shapeKit) does drag and drop
with Fabric.js 5.3: Fabric draws the shapes on a canvas and gives
selection, dragging and corner handles for free. There, Fabric's canvas
*is* the data. Here the Rust model is the data and Rust's SVG is what
customers will see, so Fabric would be a second renderer that has to agree
with the first (rounded ends and triangle sides stretched mid-drag, and
rotation/skew to switch off because the model has no rotation). A small
layer on the SVG avoids that: **dragging only writes numbers into the
form's boxes**, exactly as typing would, and the live preview (M4c) sends
them to Rust, which redraws and checks. The form stays the single source of
truth on the page; typing still works for exact values.

From ShapeKit, deliberately kept: click to select, corner handle to
resize, Delete removes, Cmd/Ctrl+Z undoes with snapshots after each change,
Cmd/Ctrl+C then V pastes a copy moved by 10, and shortcuts never fire
while typing in a box.

Details worth knowing:
- **Screen → template units** with the SVG's own transform
  (`getScreenCTM().inverse()`), so it's right at any drawing size. Checked:
  a 120 px drag on a drawing at 1.2 units/px moved the shape 144 units.
- **While dragging, the shape slides on screen** (an SVG `transform`); the
  boxes change once, on release. Live-preview replies are ignored mid-drag
  so the drawing isn't swapped out under the pointer.
- **Resizing shows a dashed box**, not a stretched shape: stretching would
  bend a rounded end or a triangle wrongly. Rust redraws it on release.
- **Numbers are kept to what the boxes accept** (their own `min`/`max`,
  written by the server), whole numbers only. Past the canvas edge is
  allowed and listed as a problem, as when typing.
- **Duplicate is a Rust action** (`editing::duplicate_row`, a ⧉ button on
  each row, so it works without JavaScript); ⌘V presses that button.
  Delete ticks the row's Remove box. Undo restores the form's values.
- **Undo covers changes since the page loaded.** Add, Duplicate and the
  arrows go through the server and reload the page (and its history).
  Making them client-side would mean building rows in JS; not worth it yet.
- **The drawing keeps its proportions** (a collar is wide and short) with a
  height cap, instead of a fixed height that left a collar in a tall empty
  box. "Bigger drawing" raises the cap and widens the column (remembered
  per browser). In the editor the drawing shows a little past the canvas,
  with the canvas edge dashed, so handles at the edge can be grabbed and a
  shape dragged out stays visible.
- **Touch:** pointer events cover mouse, pen and touch; the drawing sets
  `touch-action: none` so a drag on it doesn't scroll the page.

Checked in headless Firefox by doing a real task (copy the collar, add a
shape, drag, resize, nudge, undo, copy/paste, delete the copy, type in a
box, save), after the lesson from the first real use.

## Components and standard widths (M4e-2)

Katiana's ask after trying the editor: shapes that **move as one**, a
**component tray**, and no fiddly resizing, because biothane comes in
standard widths (3/8", 1/2", 5/8", 3/4", 1", 1.5", as sold by makers in
the Fi maker marketplace) and everything on a collar is sized from it.

**Decided (2026-11-23):** a template can be *built* from components
(`components.rs`, pure). A `Build` is a strap width, a direction (a collar
lies across, a leash hangs down) and components, each placed **at a
distance along the strap**. Each component is a Rust function that draws
its shapes from the width: a keeper is a bit wider than the strap, a
buckle frame 1.5× the width, rivets scale, the Fi mount's keepers fit the
strap while the tracker itself has a fixed size. Components stay **live**
(her choice): change the width and everything redraws (stored in M4e-3).

- **Parts vs components.** Parts stay color-only; components are the
  "move as one" unit. They can't be the same thing: a Fi mount mixes
  parts (two keepers, hardware rivets, a fixed-black tracker).
- **Positions along the strap, not x/y.** A component can only slide along
  the strap, which is the snapping the editor needs (M4f): a keeper always
  sits centred on the strap. Drawing happens in strap coordinates and one
  helper maps them to x/y for either direction.
- **Units are millimetres for widths; lengths are drawing lengths.** A real
  1.8 m leash at 16 mm wide would be a hairline, so lengths are shortened.
- **Rounding edges, not sizes.** Shapes are computed in fractions and
  rounded at the end. Rounding each piece's position and size separately
  left 1-unit gaps or overlaps where pieces meet (a strap and its point,
  Strap A and Strap B); rounding the *edges* keeps neighbours touching. A
  test caught it (360 vs 361).
- **The Fi collar's structure** comes from maker diagrams Katiana shared
  (used for structure only): Strap A (buckle, strapkeeper, D-ring,
  nameplate) and Strap B (tail) joined through the tracker, a keeper with
  clipped corners and two rivets on each side. Up to 7 colored parts.
- **The first examples stay hand-drawn for now.** The three M4a examples
  are what the request tests are built around; the component-built ones
  (classic collar, Fi classic, Fi quick release, leash with handle) are
  added next to them. Converting the old ones is decided with M4e-3.
- Tested: every example at every width has no problems and fits its
  canvas; a wider strap makes every part bigger while lengths stay; moving
  one component moves only its shapes; parts get the right palettes.

## Live components: stored, redrawn, kept on the strap (M4e-3)

**Every example is now built from components** (Katiana's choice): leashes
single and two tone, collars classic and two tone, and the two Fi collars.
The first hand-drawn examples live on as test fixtures (`fixtures.rs`),
because the shapes table and drag layer still need hand-drawn shapes to
test against.

- **A template = an optional build + custom shapes.** `Template::build` holds
  the width, direction, where the strap starts on the canvas (`origin`) and
  the components; `pieces` are the maker's own shapes, drawn on top.
  `Template::drawn_pieces()` is what the drawing and every check use.
- **Changing the width moves nothing else.** The strap keeps its start, so
  custom shapes stay lined up; if a wider buckle needs room past the top or
  left edge, the build *and* the custom shapes shift together, and the
  canvas grows (or, with no custom shapes, is fitted exactly).
- **Components stay on the strap.** At a wider width a keeper or a row of
  holes (spaced by the width) can run past the tail. Rather than flagging
  it and leaving the maker to fix it, Rust slides it back just far enough
  (`Build::keep_on_strap`), when a starter is made and when the width
  changes. A new check, "goes past the end of the strap", lists what still
  can't fit. The check found this in the starters themselves: the classic
  collar's holes ran off the tail at 1".
- **Storage (migration 0004):** `builds` (one row per built template) and
  `components` (one column per setting, NULL where it doesn't apply, a
  per-kind CHECK, hardware a part OR a fixed color, a split strap always
  with its second part). Parts are zone ids with two-column foreign keys,
  as for pieces, so a component can't use another template's part. Saving
  deletes pieces and the build (components cascade) before zones.
- **Renames reach components** (and swaps still work), and a part a
  component uses can't be removed; "Used by" names the components.
- **In the editor:** a Strap width select ("Change width") and a read-only
  list of components (kind, place along the strap, parts). Built shapes are
  drawn with `data-component` and have no row in the shapes table (-1 in
  `data-rows`), so clicking them selects nothing yet: moving and adding
  components is the tray (M4f).
- Migration checked on a backup of the real database (still at migration 2,
  so 0003 and 0004 ran together): all 34 pieces identical, every page loads.

## Components in the editor: one drawing form and a tray (M4f-1)

**Decided (2026-11-30):** component rows join the custom shapes in ONE
form (the "drawing form"): one Save, one live preview, one "Not saved yet"
note and one undo history for everything drawn. Two forms would have meant
two unsaved states that could each throw the other's changes away, and
the drag layer (M4f-2) can write a component's place the same way it
writes a shape's X/Y. The component rows sit in their own section of the
page and join the form with the HTML `form="shapes-form"` attribute (a form
can't wrap the section because the width select is a form of its own).

- **Each row shows only its kind's boxes** (a keeper: name, place, part;
  holes: name, place, count). Which boxes a kind uses is one list
  (`component_rows::KINDS`), read by the page and by `apply_components`,
  checked by a test against every example.
- **Positions stay "along the strap".** The only place box is "Along the
  strap", so a component can't be put off the strap's line by typing.
- **Only unsaveable things are refused** (not a number, no name, a part
  that doesn't exist, removing the strap). A component past the end saves
  as a draft and is listed as a problem, as with shapes.
- **The tray** ("+ Keeper", "+ Nameplate"…) appends a ready row where that
  kind belongs (buckle and clip at the start, handle and quick-release end
  at the end, the rest halfway), colored like its neighbours: the strap's
  part, and the hardware part the other metal uses (else a fixed grey).
  Giving it its own color is a new part plus one select, kept explicit
  rather than auto-creating parts from the drawing form. It's a server
  round trip, like "Add a shape", and works without JavaScript.
- **A form without a components section leaves them alone** (`None`, not
  an empty list), so a hand-drawn template's form, or an older page, can't
  wipe a build by accident.
- **Width stays its own form**, saved at once (re-deriving every row after a
  width change inside an unsaved form would need the strap's origin in the
  form too). The "Leave page?" question covers unsaved drawing changes.
- **Script:** component boxes are outside the `<form>` element, so their
  events don't bubble through it; `editor.js` listens on the document and
  keeps events whose `event.target.form` is the drawing form.
- Not yet: reordering components (new ones go on top, which suits keepers
  and plates), components on a blank template, dragging them (M4f-2).
- Checked in headless Firefox: tray → focused new row, live redraw on
  typing a place, Fixed box un-greys, Cmd+Z, Enter in a component box saves.
  (Firefox puts the cursor at the start of a number box when WebDriver
  types into it, so empty the box first in tests.)

## Dragging components along the strap, and Ungroup (M4f-2)

**Snapping (Katiana's choice, 2026-11-30): both** to other components and
to round numbers. A dragged component snaps to the nearest snap point
within 8 screen pixels (another component's place, or the strap's start,
split and end), shown by a dashed guide line; otherwise to every 5 mm.

- **Moves as one, only along the strap.** All of a component's shapes slide
  together (ring edges too); movement across the strap is ignored, so a
  keeper can't be dragged off its line. The drop writes the "Along the
  strap" box and Rust redraws, as for shapes.
- **Rust says where things are, the script only measures.** The drawing
  carries `data-axis`, `data-origin` (strap start on the canvas),
  `data-components` (drawn component → form row, since removed rows draw
  nothing) and `data-snap` (`Build::snap_points`, tested). The one rule in
  the script is "nearest point within reach", because reach is in screen
  pixels and depends on the zoom; putting it in Rust would mean a request
  per pointer move.
- **Click selects** (all its shapes outlined, its row flashed); the strap
  is selectable but not draggable (moving it would move everything, and
  its start is the build's origin, not a row). Arrow keys along the strap
  nudge (Shift 10), Delete ticks Remove; Cmd+C/V stays shapes-only.
- **Ungroup** (a row button, server side like the tray): the component's
  shapes, as currently drawn from the unsaved form, become custom shape
  rows at the end of the table, and its row goes. They stop following the
  width (the button's tooltip says so), and they're drawn on top of the
  components now. The strap can't be ungrouped. If the components can't be
  drawn right now, the page lists why instead.
- Checked in headless Firefox with real pointer drags: free drag rounds to
  5, a drop 2 px from the D-ring snaps onto it with the guide showing, all
  three nameplate shapes move together, Shift+Right nudges 10, the strap
  stays put, Delete, Ungroup, and a leash (vertical) ignores sideways
  movement. Pressing on a spot where another component is drawn on top
  picks that one (the walkthrough first got this "wrong" by dropping the
  plate under the Fi keeper: correct behaviour).

## Components on any template; a drawing that stays put (2026-11-30)

Katiana's feedback after M4f: the drawing jumped when the "Not saved yet"
note appeared (it sat above the drawing), and blank templates had no
component tray.

- **The note goes under the drawing**, above the list of part colors (so
  its Save button stays in view in the sticky column). The live panel is
  now drawing → note/errors → part colors → problems, each replaced on its
  own; checked in Firefox: the drawing's position is identical before and
  after a drag makes the note appear.
- **"Start with a strap"** on any template without components (blank or
  hand-drawn): width, direction (across / hanging down), length and the
  part that colors it (default: a new part "Strap", offering the strap
  palette). `components::start_build` places the strap's start far enough
  in for a buckle (horizontal) or a clip (vertical) to fit before it, and
  grows the canvas if needed; existing custom shapes stay where they are,
  drawn on top. Saved at once, like the width, then the tray and dragging
  work as on the examples.

## Components only, and the maker's own components (M4g)

**Decided (Katiana, 2026-11-30):** templates are built only from
components; anything the built-ins don't cover, the maker draws as her own
component from shapes. Her answers: her own components **scale with the
strap** (drawn at one width; placed at another, scaled by the ratio, like
the built-ins); her existing shape-only templates are **rebuilt as new
copies** next to the originals (she compares and deletes the old ones);
"Custom shapes" leave templates and Ungroup becomes "Copy into my own
component"; all before M5. Known limit: one strap per template (a
harness later would need several).

### M4g-1: component designs are small templates

- **Stored as a template** plus a row in `component_designs` (migration
  0005: which templates are designs, and the strap width each is drawn
  at). The design's parts are its **color slots** (on a template, each slot
  is filled by one of the template's parts, M4g-2); its pieces are its
  shapes. So the editor, shapes table, live preview, drag layer and all the
  checks are reused unchanged; only the address (`/components/{id}`), a few
  labels and a reference strap differ. The lists keep them apart
  (`list_templates` excludes designs, `list_designs`).
- **The canvas centre is the anchor**: it sits on the strap's middle line
  at the place along the strap. The editor draws the strap at the design's
  width as a grey band through it, and a dashed line across at the anchor
  (`designs::reference_svg`, never part of the design).
- **A new design** gets a canvas of 10 × 5 strap widths, a slot "Main"
  offering the strap palette, and a keeper-sized shape on the anchor, so it
  starts ready rather than empty.
- Templates and components share one name space (one table, NOCASE
  unique), so a clash says "template or component".
- Checked: migration 0005 on a copy of the real database (every page
  loads); in Firefox, a new design, changed to a triangle and dragged with
  the live preview keeping the reference strap, saved, listed under
  Components and not under Templates.

### M4g-2: your components on templates

- **`Component::Custom { design, slots }`**: the design (name, drawn-at
  width, drawing) is embedded so a build stays pure and draws itself;
  templates refer to a design by name, as zones refer to palettes. `slots`
  says which template part fills each color slot.
- **Drawing:** each shape is scaled by `strap width / drawn-at width`
  around the anchor, which lands at the component's place on the strap's
  middle line; on a strap that hangs down, along and across swap (a
  transpose, so a triangle pointing right points down, like the built-ins'
  `Pen::side`). A slot with no part keeps its name, so the template's
  checks say "uses the part \"Main\", which doesn't exist".
- **Storage (migration 0006):** `components` rebuilt with kind `custom` and
  a `design_id` (only links are stored, so **editing a design changes every
  template using it**); `component_slots (component, slot, zone)` with the
  usual two-column foreign key. A design in use can't be deleted (foreign
  key; the page names the templates, 409).
- **The tray** lists your designs after the built-ins (`design:Name`), on
  built templates and in the "Start with a strap" form. A new one is placed
  halfway along; each slot takes the template part of the same name, else
  the strap's part if it offers the slot's palette, else the first part
  that does, else the strap's part. Its row has one part select per slot.
- **Bug caught on the way:** loading the designs read every template's
  components (the query isn't filtered when loading "all"), found the
  custom one, and loaded the designs again: endless recursion, a stack
  overflow only in the server (tests run with a bigger stack and different
  data order). Now only the loaded templates' components are read on.
- Checked on a copy of the real database (migration 0006, every page) and
  in Firefox: design → tray → slot filled with the strap's part → saved,
  "Ready"; on a leash the triangle points down the strap.

### M4g-3: templates are components only; her templates rebuilt

- **No new shapes on templates.** The shapes section shows only on a
  component design, or on a template that still has shapes from before
  components ("Old shapes": change or remove them, nothing to add; no Add
  or ⧉ buttons, and the server refuses new rows with 400). A template
  without old shapes has no shapes section at all; its drawing form is an
  empty shell the component rows join, so its problems now show in the
  components section (a test caught them vanishing) and it has a visible
  "Save drawing" button there.
- **Ungroup is gone; "Copy into my own component" replaces it.** It turns
  the component (as the form has it now) into a new design called "X copy"
  (or "X copy 2"…), drawn at the template's width so it looks identical
  placed back (tested shape for shape), each part it uses becoming a slot
  of the same name and palette. Trick: draw it once far from any edge to
  measure its reach from the anchor, then again with the anchor at the
  centre of a canvas just that big: no negative coordinates. The template
  isn't changed (unsaved edits are kept on the page); the copy appears in
  the tray, with a link to change its shapes.
- **Her four shape-only templates were rebuilt as copies** in her database
  (backup `visualizer.db.before-m4g3`), through the app's own forms (a
  script posting what the pages post): "Leash: single color / two tone
  (components)" at 5/8", "Collar: two tone (components)" at 1", and "Collar
  with Fi Keppers (components)" = the two-tone collar plus a new component
  "Fi Kepper" (her three overlapping triangles, slot "Keeper", drawn at
  1-1/2", the nearest width to her 40-unit strap). Every part name matched
  the starters'; all four are "Ready". The originals are untouched for her
  to compare and delete.

## The customer view: tap a color, tap a part (M5)

Split (Katiana, 2026-12-01; milestones are named M#letter from now on):
M5a the page itself, server-rendered; M5b a small script so taps don't
reload; M5c the same tap-to-color on the editor's drawing (her choice).

### M5a: the whole state in the address

- **`/try` and `/try/{id}`**, with their own layout (no maker menu), so
  the customer side can go online later on its own. Only templates with no
  problems are listed or found (drafts and component designs are 404).
- **State in the link:** `?part:Strap=Cherry&palette=Biothane&pick=Juniper`
  (`trying::Trial`, pure). Every tap is a plain link, so it works without
  JavaScript; the back button undoes a tap; copying the address shares the
  combination. Names, not ids: readable, and the model already maps part →
  color by name. Stale names in an old link are skipped (the example color
  shows), never an error.
- **Tap a color, then a part:** the color stays in hand so it can go on
  several parts; tapping it again puts it down. A part is tapped in the
  drawing (each colorable piece is an SVG link, `render::svg_with_links`,
  named for screen readers) or by its name in the list (bigger target on a
  phone). `tap=<part>` paints and redirects to the clean address (Post/
  Redirect/Get for a GET that changes the page state), or shows why not in
  the customer's words: "Hardware doesn't come in Juniper. It comes in:
  Silver, Brass, Black." / "Rose is out of stock right now".
- **Never grey:** parts the customer hasn't chosen show the example colors,
  marked "example" in the list, so "which color goes where" is always
  spelled out per part (a lesson from her manual approach).
- Colors are grouped by the palettes the template's parts use (strap
  colors before hardware); out-of-stock colors are shown but not tappable;
  "Colors on screen are approximate" is on the page.
- Checked in Firefox on a copy of her database with real clicks.
  Gotcha: her database's recent changes were still in `visualizer.db-wal`;
  a copy must take the `-wal` and `-shm` files too.

### M5b: taps without reloading

- **`static/try.js` (~60 lines, no rules):** a tap on a link to the same
  product fetches that very address (after a part tap the server's
  redirect is followed) and swaps the parts marked `data-swap` (drawing,
  part list, colors). The address follows with `history.pushState`, so Back
  still undoes a tap and the link still shares; Back/Forward re-fetch. A
  refusal keeps the address. If anything fails, it falls back to loading
  the page normally. No new endpoint: the server's page *is* the answer.
- **Accessibility kept:** the hint and the message keep their elements and
  only change words (live regions are announced only if the element stays);
  focus returns to the tapped color or part name (`data-focus`).
- **Phone:** colors come under the drawing, so the drawing sticks to the top
  while they scroll underneath. A sticky box only sticks inside its parent,
  so on narrow screens the drawing's section is `display: contents` (its
  children join the page grid), and the box gets a solid background (it
  was see-through and slid over the part list: caught in the 375 px check).
- Checked in Firefox on a copy of her data: no page loads after taps
  (`performance` navigation count stays 1), address, focus, refusal, Back;
  375 px frame (hosted on the app's own origin: an `about:blank` page shows
  nothing in the frame).

### M5c: trying colors on the editor's drawing (Katiana's choice)

- **Same rules, same words as the customer page:** the editor's preview
  endpoint applies `Trial` (pick, tap, put down) and draws with
  `Trial::design`, so a maker sees exactly what a customer would, including
  "Hardware doesn't come in Juniper…".
- **State in hidden `try:` fields** of the drawing form, inside the live
  panel (`#live-try`): every preview sends them and gets them back updated.
  The prefix keeps them apart from the form's own fields; saving ignores
  them, and they aren't part of the template, so painting never marks the
  template "not saved yet". A re-shown page (tray, Add…) keeps them; a save
  or reload starts from the example colors again.
- **Two modes in one drawing:** a click normally selects a shape or
  component (to drag it). While a color is in hand (`data-picked`, set by
  the server) a click on a part paints it instead, with a crosshair cursor;
  Escape or clicking the color again puts it down. The script only sends
  what was clicked (`try_pick`, `try_tap`, `try_drop`).
- Works on component designs too (their color slots).
- Checked in Firefox on a copy of her data: pick → click the strap →
  painted, nothing selected or moved, not "unsaved"; refusal message; Esc;
  normal selecting again; an edit keeps the tried colors.

## New parts from a component's row (2026-12-01)

Katiana: a Fi mount's two sides need their own colors. They always had
their own part selects (Keeper A, Keeper B), but the tray filled both with
the strap's part, and a new part meant a trip to the Parts form first.

- Every strap-like part select now ends with **"New part “…”"** (a Fi
  mount suggests "Fi keeper A" / "Fi keeper B", a strap's second piece
  "Strap B", anything else its own name). The part is made when the drawing
  is saved, offering the strap's palette (change it under Parts); a name
  that exists is reused, and asked twice it's made once.
- **A Fi mount from the tray** gets "Fi keeper A" and "Fi keeper B" straight
  away (new, or the existing ones), so each side can be colored on its own,
  in the editor and by customers.
- This refines M4f-1's "kept explicit rather than auto-creating parts": it
  is still the maker's explicit choice, one select away.

## Respecting other people's work

The app was inspired by one company's tool, but the repo contains no
product photos, logos or color lists from it: the example templates and
colors are original. Makers' own uploads stay on their machine.
