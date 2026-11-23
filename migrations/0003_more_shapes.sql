-- Migration 0003: rounded rectangles, clipped corners and rings (M4e).
--
-- Why: real collars have parts the first four shapes can't draw: a
-- nameplate or strapkeeper (rounded rectangle), the keepers that hold a Fi
-- tracker (corners cut off at 45°), and rings, which are outlines rather than
-- filled shapes (a D-ring, a buckle frame, an O-ring).
--
-- * The new shapes keep their corner size in `r` (the corner radius, or how
--   far the corners are cut), so no new size column is needed.
-- * `ring` is NULL for a filled piece, else the outline's thickness (> 0).
--   It's a column, not a shape, because any shape can be a ring: a D-ring
--   is a rounded end drawn as a ring, a buckle frame a rounded rectangle.
--
-- SQLite can't change a CHECK constraint in place, so the table is rebuilt:
-- create the new one, copy every row, drop the old one, rename. Nothing
-- references `pieces`, so dropping it breaks no foreign key; the rows keep
-- their ids and positions.

CREATE TABLE pieces_new (
    id          INTEGER PRIMARY KEY,
    template_id INTEGER NOT NULL REFERENCES templates (id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    label       TEXT    NOT NULL DEFAULT '',
    shape       TEXT    NOT NULL
                CHECK (shape IN ('rect', 'rounded_end', 'triangle', 'circle',
                                 'rounded_rect', 'clipped')),
    x           INTEGER NOT NULL CHECK (x >= 0),
    y           INTEGER NOT NULL CHECK (y >= 0),
    w           INTEGER CHECK (w >= 0),
    h           INTEGER CHECK (h >= 0),
    r           INTEGER CHECK (r >= 0),
    side        TEXT    CHECK (side IN ('top', 'bottom', 'left', 'right')),
    zone_id     INTEGER,
    fixed_hex   TEXT
                CHECK (fixed_hex GLOB '#[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]'),
    ring        INTEGER CHECK (ring > 0),
    UNIQUE (template_id, position),
    CHECK ((zone_id IS NULL) <> (fixed_hex IS NULL)),
    CHECK (CASE shape
        WHEN 'rect'   THEN w IS NOT NULL AND h IS NOT NULL AND r IS NULL AND side IS NULL
        WHEN 'circle' THEN r IS NOT NULL AND w IS NULL AND h IS NULL AND side IS NULL
        WHEN 'rounded_rect' THEN w IS NOT NULL AND h IS NOT NULL AND r IS NOT NULL AND side IS NULL
        WHEN 'clipped'      THEN w IS NOT NULL AND h IS NOT NULL AND r IS NOT NULL AND side IS NULL
        ELSE               w IS NOT NULL AND h IS NOT NULL AND r IS NULL AND side IS NOT NULL
    END),
    -- Two columns, so a piece can only use a zone of ITS OWN template.
    FOREIGN KEY (zone_id, template_id) REFERENCES zones (id, template_id)
        ON DELETE NO ACTION
) STRICT;

INSERT INTO pieces_new
    (id, template_id, position, label, shape, x, y, w, h, r, side, zone_id, fixed_hex)
SELECT id, template_id, position, label, shape, x, y, w, h, r, side, zone_id, fixed_hex
FROM pieces;

DROP TABLE pieces;
ALTER TABLE pieces_new RENAME TO pieces;
