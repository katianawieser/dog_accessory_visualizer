-- Migration 0004: templates built from components (M4e-3).
--
-- Why: a template can be built from components (a strap, a buckle, a Fi
-- mount…) at a standard strap width, and stays "live": change the width and
-- every component redraws. So the components are stored, not just the
-- shapes they draw (see src/components.rs and docs/DESIGN.md).
--
-- * `builds`: at most one per template (the template id IS the key). A
--   template without a row here is drawn from its pieces only.
-- * `components`: like `pieces`, in drawing order (`position`), one column
--   per setting a kind can have, NULL where it doesn't apply, and a CHECK
--   that each kind has what it needs.
-- * Parts are referred to by zone id with a two-column foreign key, as in
--   `pieces`, so a component can only use a part of its own template, and a
--   part can't be removed while a component uses it (the app also says so
--   in words first).
-- * Hardware is a part (`metal_zone_id`) or a fixed color (`metal_hex`, a
--   black plastic buckle), never both.
-- * A strap's `split_at` and its second part (`part_b_zone_id`) come
--   together: a strap cut in two has a color for each piece.

CREATE TABLE builds (
    template_id INTEGER PRIMARY KEY REFERENCES templates (id) ON DELETE CASCADE,
    strap_width TEXT    NOT NULL
                CHECK (strap_width IN ('3/8', '1/2', '5/8', '3/4', '1', '1-1/2')),
    axis        TEXT    NOT NULL CHECK (axis IN ('horizontal', 'vertical')),
    origin_x    INTEGER NOT NULL CHECK (origin_x >= 0),
    origin_y    INTEGER NOT NULL CHECK (origin_y >= 0)
) STRICT;

CREATE TABLE components (
    id             INTEGER PRIMARY KEY,
    template_id    INTEGER NOT NULL REFERENCES builds (template_id) ON DELETE CASCADE,
    position       INTEGER NOT NULL,
    label          TEXT    NOT NULL DEFAULT '',
    kind           TEXT    NOT NULL
                   CHECK (kind IN ('strap', 'classic_buckle', 'quick_release', 'd_ring',
                                   'keeper', 'nameplate', 'tip_overlay', 'fi_mount',
                                   'rivet', 'hole_row', 'clip', 'handle')),
    at             INTEGER NOT NULL CHECK (at >= 0),
    length         INTEGER CHECK (length > 0),
    end_style      TEXT    CHECK (end_style IN ('square', 'rounded', 'pointed')),
    half           TEXT    CHECK (half IN ('start', 'end')),
    count          INTEGER CHECK (count > 0),
    split_at       INTEGER CHECK (split_at >= 0),
    part_zone_id   INTEGER,
    part_b_zone_id INTEGER,
    metal_zone_id  INTEGER,
    metal_hex      TEXT
                   CHECK (metal_hex GLOB '#[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]'),
    UNIQUE (template_id, position),
    CHECK (metal_zone_id IS NULL OR metal_hex IS NULL),
    CHECK (CASE kind
        WHEN 'strap' THEN length IS NOT NULL AND end_style IS NOT NULL
                          AND part_zone_id IS NOT NULL
                          AND (split_at IS NULL) = (part_b_zone_id IS NULL)
        WHEN 'keeper'      THEN part_zone_id IS NOT NULL
        WHEN 'handle'      THEN part_zone_id IS NOT NULL
        WHEN 'hole_row'    THEN count IS NOT NULL
        WHEN 'nameplate'   THEN part_zone_id IS NOT NULL
                                AND (metal_zone_id IS NOT NULL OR metal_hex IS NOT NULL)
        WHEN 'tip_overlay' THEN length IS NOT NULL AND part_zone_id IS NOT NULL
                                AND (metal_zone_id IS NOT NULL OR metal_hex IS NOT NULL)
        WHEN 'fi_mount'    THEN part_zone_id IS NOT NULL AND part_b_zone_id IS NOT NULL
                                AND (metal_zone_id IS NOT NULL OR metal_hex IS NOT NULL)
        WHEN 'quick_release' THEN half IS NOT NULL
                                AND (metal_zone_id IS NOT NULL OR metal_hex IS NOT NULL)
        -- classic_buckle, d_ring, rivet, clip: just their hardware
        ELSE metal_zone_id IS NOT NULL OR metal_hex IS NOT NULL
    END),
    FOREIGN KEY (part_zone_id, template_id)   REFERENCES zones (id, template_id),
    FOREIGN KEY (part_b_zone_id, template_id) REFERENCES zones (id, template_id),
    FOREIGN KEY (metal_zone_id, template_id)  REFERENCES zones (id, template_id)
) STRICT;
