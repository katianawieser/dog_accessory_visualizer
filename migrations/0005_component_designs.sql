-- Migration 0005: component designs (M4g).
--
-- Why: makers design their own components (a triangle keeper, a charm…)
-- from shapes, and templates are built only from components. A design is
-- stored as a small template: its parts are the design's color "slots"
-- (filled by a template's parts when the design is placed), its pieces are
-- its shapes, drawn around the canvas centre (the point that sits on the
-- strap's middle line). This table says which templates are designs, and
-- the strap width each is drawn at: on a template with another width, the
-- design is scaled by the ratio of the two (Katiana's choice).
--
-- Reusing `templates` keeps one editor, one set of shape rules and one set
-- of checks for both. The lists keep them apart (templates vs components).

CREATE TABLE component_designs (
    template_id INTEGER PRIMARY KEY REFERENCES templates (id) ON DELETE CASCADE,
    strap_width TEXT    NOT NULL
                CHECK (strap_width IN ('3/8', '1/2', '5/8', '3/4', '1', '1-1/2'))
) STRICT;
