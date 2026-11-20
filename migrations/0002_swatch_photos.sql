-- Migration 0002: a photo of each color's real material.
--
-- Why: printed color cards don't match the real material (one purple looked
-- much bluer in person), so the maker can photograph the material and take
-- the color from the photo. Only the record is here; the file is on disk,
-- named `<id>.<extension>` (see src/photos/mod.rs).
--
-- * One photo per swatch (UNIQUE): it's a reference for one color, and a new
--   upload replaces it. Several photos per color (different light) could come
--   later by dropping the UNIQUE.
-- * AUTOINCREMENT, unlike the other tables: SQLite then never reuses an id,
--   even after the newest photo is deleted. Photo URLs (/photos/7) are cached
--   by the browser "forever", so a reused id would show the old picture.
-- * Deleting a swatch deletes its photo record (CASCADE); the app removes the
--   files itself, since the database can't.
-- * Hardware photos (M7) will need another owner column; Munchiko's photos
--   table shows that pattern (one nullable column per owner, CHECK exactly one).

CREATE TABLE photos (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    swatch_id    INTEGER NOT NULL UNIQUE REFERENCES swatches (id) ON DELETE CASCADE,
    content_type TEXT    NOT NULL
                 CHECK (content_type IN ('image/jpeg', 'image/png', 'image/webp', 'image/gif'))
) STRICT;
