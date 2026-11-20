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

## Respecting other people's work

The app was inspired by one company's tool, but the repo contains no
product photos, logos or color lists from it: the example templates and
colors are original. Makers' own uploads stay on their machine.
