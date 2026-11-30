-- Migration 0006: the maker's own components on templates (M4g-2).
--
-- Why: a template's component can now be one of the maker's own designs
-- (migration 0005). Such a component points at its design, and says which
-- of the template's parts fills each of the design's color slots.
--
-- * `components` gains the kind 'custom' and a `design_id`. A design in use
--   can't be deleted (the foreign key refuses; the app explains which
--   templates use it). Editing a design changes every template using it:
--   only the link is stored, never a copy of its shapes.
-- * `component_slots`: one row per (component, slot), the slot by name
--   (NOCASE, as names everywhere) and the part as a zone id with the same
--   two-column foreign key as everywhere else, so a slot can only be filled
--   by a part of the component's own template.
--
-- SQLite can't change a CHECK constraint in place, so `components` is
-- rebuilt as in migration 0003: create, copy every row (ids kept), drop,
-- rename. Nothing references `components` yet, so no foreign key breaks.

CREATE TABLE components_new (
    id             INTEGER PRIMARY KEY,
    template_id    INTEGER NOT NULL REFERENCES builds (template_id) ON DELETE CASCADE,
    position       INTEGER NOT NULL,
    label          TEXT    NOT NULL DEFAULT '',
    kind           TEXT    NOT NULL
                   CHECK (kind IN ('strap', 'classic_buckle', 'quick_release', 'd_ring',
                                   'keeper', 'nameplate', 'tip_overlay', 'fi_mount',
                                   'rivet', 'hole_row', 'clip', 'handle', 'custom')),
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
    design_id      INTEGER REFERENCES component_designs (template_id),
    UNIQUE (template_id, position),
    CHECK (metal_zone_id IS NULL OR metal_hex IS NULL),
    CHECK ((design_id IS NOT NULL) = (kind = 'custom')),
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
        WHEN 'custom'      THEN design_id IS NOT NULL
        -- classic_buckle, d_ring, rivet, clip: just their hardware
        ELSE metal_zone_id IS NOT NULL OR metal_hex IS NOT NULL
    END),
    FOREIGN KEY (part_zone_id, template_id)   REFERENCES zones (id, template_id),
    FOREIGN KEY (part_b_zone_id, template_id) REFERENCES zones (id, template_id),
    FOREIGN KEY (metal_zone_id, template_id)  REFERENCES zones (id, template_id)
) STRICT;

INSERT INTO components_new
    (id, template_id, position, label, kind, at, length, end_style, half, count,
     split_at, part_zone_id, part_b_zone_id, metal_zone_id, metal_hex)
SELECT id, template_id, position, label, kind, at, length, end_style, half, count,
       split_at, part_zone_id, part_b_zone_id, metal_zone_id, metal_hex
FROM components;

DROP TABLE components;
ALTER TABLE components_new RENAME TO components;

CREATE TABLE component_slots (
    component_id INTEGER NOT NULL REFERENCES components (id) ON DELETE CASCADE,
    slot         TEXT    NOT NULL COLLATE NOCASE,
    template_id  INTEGER NOT NULL,
    zone_id      INTEGER NOT NULL,
    PRIMARY KEY (component_id, slot),
    FOREIGN KEY (zone_id, template_id) REFERENCES zones (id, template_id)
) STRICT;
