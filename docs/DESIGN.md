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

## Web: server-rendered pages, no JavaScript (yet)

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

## Respecting other people's work

The app was inspired by one company's tool, but the repo contains no
product photos, logos or color lists from it: the example templates and
colors are original. Makers' own uploads stay on their machine.
