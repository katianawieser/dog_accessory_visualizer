-- Migration 0001: the initial schema.
--
-- A migration is a numbered SQL script that moves the database from one
-- version to the next. sqlx records which ones have already run (in its own
-- `_sqlx_migrations` table), so each script runs exactly once per database.
-- To change the schema later we add 0002_..., we never edit this file.
--
-- Conventions (the same as Munchiko Calendar):
-- * Tables are STRICT: SQLite refuses to store the wrong type in a column.
-- * `id INTEGER PRIMARY KEY` makes SQLite assign the next free number.
-- * Enums are lowercase TEXT limited by CHECK (column IN (...)).
-- * Names are `COLLATE NOCASE`, so UNIQUE treats "Tip" and "tip" as the same
--   name, matching how the app compares names. The app trims spaces first.
-- * Colors are TEXT '#rrggbb' in lowercase; the CHECK's GLOB pattern allows
--   nothing else, so any color read back is safe to put in an SVG.
-- * `position` columns keep the maker's order (palette order, zone order,
--   drawing order of pieces).
-- * ON DELETE: CASCADE = delete this row too; NO ACTION = refuse the delete
--   while this row still points at it (reported as "still in use").

-- A named set of colors: "Biothane", "Hardware finish".
CREATE TABLE palettes (
    id   INTEGER PRIMARY KEY,
    name TEXT    NOT NULL COLLATE NOCASE UNIQUE CHECK (name <> '')
) STRICT;

-- A color for sale. Belongs to one palette and goes with it when the palette
-- is deleted. Color names are unique within their palette ("Black" can be a
-- strap color and a hardware finish).
CREATE TABLE swatches (
    id           INTEGER PRIMARY KEY,
    palette_id   INTEGER NOT NULL REFERENCES palettes (id) ON DELETE CASCADE,
    position     INTEGER NOT NULL,
    name         TEXT    NOT NULL COLLATE NOCASE CHECK (name <> ''),
    hex          TEXT    NOT NULL
                 CHECK (hex GLOB '#[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]'),
    availability TEXT    NOT NULL DEFAULT 'available'
                 CHECK (availability IN ('available', 'limited', 'out_of_stock')),
    UNIQUE (palette_id, name)
) STRICT;

-- A product shape: its canvas size in the template's own units.
CREATE TABLE templates (
    id     INTEGER PRIMARY KEY,
    name   TEXT    NOT NULL COLLATE NOCASE UNIQUE CHECK (name <> ''),
    width  INTEGER NOT NULL CHECK (width > 0),
    height INTEGER NOT NULL CHECK (height > 0)
) STRICT;

-- A part the customer colors ("Strap", "Tip"), with the palette it offers.
-- A palette can't be deleted while a zone still offers it.
CREATE TABLE zones (
    id          INTEGER PRIMARY KEY,
    template_id INTEGER NOT NULL REFERENCES templates (id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    name        TEXT    NOT NULL COLLATE NOCASE CHECK (name <> ''),
    palette_id  INTEGER NOT NULL REFERENCES palettes (id) ON DELETE NO ACTION,
    UNIQUE (template_id, name),
    -- Not needed for lookups: lets `pieces` point at "zone X of template Y"
    -- with a two-column foreign key (see below).
    UNIQUE (id, template_id)
) STRICT;

-- One shape in a template, drawn in `position` order (higher = on top).
--
-- Shapes share columns instead of having a table each:
--   rect                  x, y, w, h          (x, y = top-left corner)
--   rounded_end, triangle x, y, w, h, side    (side = rounded end / tip direction)
--   circle                x, y, r             (x, y = the CENTER)
-- The big CHECK makes sure each shape has exactly its own columns filled.
-- Sizes may be 0 here: the app's template checks explain that problem to
-- the maker in words, which a database error can't.
--
-- Fill: either `zone_id` (the customer colors it) or `fixed_hex`, never both.
CREATE TABLE pieces (
    id          INTEGER PRIMARY KEY,
    template_id INTEGER NOT NULL REFERENCES templates (id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    label       TEXT    NOT NULL DEFAULT '',
    shape       TEXT    NOT NULL
                CHECK (shape IN ('rect', 'rounded_end', 'triangle', 'circle')),
    x           INTEGER NOT NULL CHECK (x >= 0),
    y           INTEGER NOT NULL CHECK (y >= 0),
    w           INTEGER CHECK (w >= 0),
    h           INTEGER CHECK (h >= 0),
    r           INTEGER CHECK (r >= 0),
    side        TEXT    CHECK (side IN ('top', 'bottom', 'left', 'right')),
    zone_id     INTEGER,
    fixed_hex   TEXT
                CHECK (fixed_hex GLOB '#[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]'),
    UNIQUE (template_id, position),
    CHECK ((zone_id IS NULL) <> (fixed_hex IS NULL)),
    CHECK (CASE shape
        WHEN 'rect'   THEN w IS NOT NULL AND h IS NOT NULL AND r IS NULL AND side IS NULL
        WHEN 'circle' THEN r IS NOT NULL AND w IS NULL AND h IS NULL AND side IS NULL
        ELSE               w IS NOT NULL AND h IS NOT NULL AND r IS NULL AND side IS NOT NULL
    END),
    -- Two columns, so a piece can only use a zone of ITS OWN template.
    -- (When zone_id is NULL, SQLite skips the check: fixed pieces are fine.)
    FOREIGN KEY (zone_id, template_id) REFERENCES zones (id, template_id)
        ON DELETE NO ACTION
) STRICT;
