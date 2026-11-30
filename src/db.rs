//! SQLite storage (Milestone 2).
//!
//! [`Repository`] is the only part of the app that knows SQL. It turns rows
//! into the types from [`crate::models`] and back, so drawing and (later) the
//! web pages never see a database row. The schema, with comments on every
//! table, is in `migrations/0001_initial_schema.sql`.
//!
//! Design notes (the same choices as Munchiko Calendar):
//! - Queries are plain strings checked when they run, not sqlx's compile-time
//!   `query!` macros, which need a live database on every build. The tests
//!   below run every query against a real in-memory SQLite.
//! - Enums are stored as lowercase text; the mapping lives here, so the
//!   domain types stay free of storage details.
//! - Loading a list avoids "N+1 queries": all templates, then all their zones
//!   in one query, then all their pieces in one query, grouped in Rust.
//! - Anything that writes several rows that must agree (a template with its
//!   zones and pieces) runs in a transaction: all of it is saved or none.
//! - Models don't carry ids; loading returns [`Saved`]`{ id, item }`.
//!
//! Saving a template **replaces** its zones and pieces (delete, then insert).
//! That's simple and always consistent; the cost is that zone and piece rows
//! get new ids on every save, so nothing should point at them by id. Saved
//! customer designs (M7) will refer to zones by name, or this changes then.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use sqlx::FromRow;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqlitePool, SqlitePoolOptions,
};

use crate::components::{
    Axis, Build, Component, CustomDesign, Half, Placed, Split, StrapEnd, StrapWidth,
};
use crate::models::*;
use crate::photos::ImageType;

/// The migrations in `migrations/`, embedded into the binary at compile time,
/// so the app can bring any database file up to date when it starts.
static MIGRATOR: Migrator = sqlx::migrate!();

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum DbError {
    /// There's no row with that id.
    NotFound { what: &'static str, id: i64 },
    /// The row can't be deleted because something else still uses it
    /// (a palette offered by a template's zone).
    InUse { what: &'static str, id: i64 },
    /// Another row already has this name (names ignore case).
    Duplicate { what: &'static str, name: String },
    /// The data can't be stored as it is, worded for the maker
    /// (a piece using a part the template doesn't have, ...).
    Invalid(String),
    /// A stored value doesn't fit the model. The schema's CHECK rules should
    /// make this impossible.
    Corrupt(String),
    /// Anything else from SQLite.
    Sqlx(sqlx::Error),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbError::NotFound { what, id } => write!(f, "there's no {what} #{id}"),
            DbError::InUse { what, id } => {
                write!(f, "{what} #{id} is still in use, so it can't be deleted")
            }
            DbError::Duplicate { what, name } => {
                write!(f, "There's already a {what} called \"{name}\".")
            }
            DbError::Invalid(msg) => f.write_str(msg),
            DbError::Corrupt(msg) => write!(f, "unexpected data in the database: {msg}"),
            DbError::Sqlx(e) => write!(f, "database error: {e}"),
        }
    }
}

impl std::error::Error for DbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            DbError::Sqlx(e) => Some(e),
            _ => None,
        }
    }
}

impl From<sqlx::Error> for DbError {
    fn from(e: sqlx::Error) -> Self {
        DbError::Sqlx(e)
    }
}

pub type Result<T> = std::result::Result<T, DbError>;

/// A UNIQUE failure on insert/update becomes a friendly `Duplicate`.
fn duplicate(err: sqlx::Error, what: &'static str, name: &str) -> DbError {
    match err.as_database_error() {
        Some(db) if db.is_unique_violation() => DbError::Duplicate {
            what,
            name: name.to_string(),
        },
        _ => DbError::Sqlx(err),
    }
}

/// A foreign-key failure from a DELETE becomes a friendly `InUse`.
fn in_use(err: sqlx::Error, what: &'static str, id: i64) -> DbError {
    match err.as_database_error() {
        Some(db) if db.is_foreign_key_violation() => DbError::InUse { what, id },
        _ => DbError::Sqlx(err),
    }
}

/// Names are stored trimmed; an empty one is refused with the maker's wording
/// (the schema's `CHECK (name <> '')` is the backstop).
fn trimmed(name: &str, problem: impl FnOnce() -> String) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        Err(DbError::Invalid(problem()))
    } else {
        Ok(name)
    }
}

// ---------------------------------------------------------------------------
// Enums <-> text
// ---------------------------------------------------------------------------

/// An enum stored in a TEXT column.
trait SqlText: Sized {
    fn to_sql(self) -> &'static str;
    fn from_sql(text: &str) -> Result<Self>;
}

/// Writes both directions of the mapping from one table, so they can't drift
/// apart. The labels must match the CHECK (... IN (...)) lists in the schema.
macro_rules! sql_text {
    ($ty:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl SqlText for $ty {
            fn to_sql(self) -> &'static str {
                match self {
                    $($ty::$variant => $text,)+
                }
            }

            fn from_sql(text: &str) -> Result<Self> {
                match text {
                    $($text => Ok($ty::$variant),)+
                    other => Err(DbError::Corrupt(format!(
                        "unknown {} {other:?}", stringify!($ty)
                    ))),
                }
            }
        }
    };
}

sql_text!(Availability {
    Available => "available",
    Limited => "limited",
    OutOfStock => "out_of_stock",
});

sql_text!(Side {
    Top => "top",
    Bottom => "bottom",
    Left => "left",
    Right => "right",
});

sql_text!(StrapWidth {
    W3_8 => "3/8",
    W1_2 => "1/2",
    W5_8 => "5/8",
    W3_4 => "3/4",
    W1 => "1",
    W1_1_2 => "1-1/2",
});

sql_text!(Axis {
    Horizontal => "horizontal",
    Vertical => "vertical",
});

sql_text!(StrapEnd {
    Square => "square",
    Rounded => "rounded",
    Pointed => "pointed",
});

sql_text!(Half {
    Start => "start",
    End => "end",
});

// ---------------------------------------------------------------------------
// Rows <-> models
// ---------------------------------------------------------------------------

fn hex_from_sql(text: &str) -> Result<Hex> {
    Hex::parse(text).map_err(|e| DbError::Corrupt(e.to_string()))
}

/// Coordinates are `u32` in the model and INTEGER (i64) in SQLite.
fn coord(value: i64) -> Result<u32> {
    u32::try_from(value).map_err(|_| DbError::Corrupt(format!("coordinate {value} out of range")))
}

/// A column the shape needs. The schema's CHECK guarantees it's there.
fn needed<T>(value: Option<T>, column: &str) -> Result<T> {
    value.ok_or_else(|| DbError::Corrupt(format!("piece without {column}")))
}

#[derive(FromRow)]
struct SwatchRow {
    id: i64,
    palette_id: i64,
    name: String,
    hex: String,
    availability: String,
}

impl SwatchRow {
    fn into_model(self) -> Result<Swatch> {
        Ok(Swatch {
            name: self.name,
            hex: hex_from_sql(&self.hex)?,
            availability: Availability::from_sql(&self.availability)?,
        })
    }
}

#[derive(FromRow)]
struct PieceRow {
    template_id: i64,
    label: String,
    shape: String,
    x: i64,
    y: i64,
    w: Option<i64>,
    h: Option<i64>,
    r: Option<i64>,
    side: Option<String>,
    /// The zone's name (from a join), or NULL for a fixed color.
    zone: Option<String>,
    fixed_hex: Option<String>,
    ring: Option<i64>,
}

impl PieceRow {
    fn into_model(self) -> Result<Piece> {
        let (x, y) = (coord(self.x)?, coord(self.y)?);
        let size = |v: Option<i64>, col| needed(v, col).and_then(coord);
        let side = || needed(self.side.as_deref(), "side").and_then(Side::from_sql);
        let shape = match self.shape.as_str() {
            "rect" => Shape::Rect {
                x,
                y,
                w: size(self.w, "w")?,
                h: size(self.h, "h")?,
            },
            "rounded_end" => Shape::RoundedEnd {
                x,
                y,
                w: size(self.w, "w")?,
                h: size(self.h, "h")?,
                end: side()?,
            },
            "triangle" => Shape::Triangle {
                x,
                y,
                w: size(self.w, "w")?,
                h: size(self.h, "h")?,
                points: side()?,
            },
            "circle" => Shape::Circle {
                cx: x,
                cy: y,
                r: size(self.r, "r")?,
            },
            "rounded_rect" => Shape::RoundedRect {
                x,
                y,
                w: size(self.w, "w")?,
                h: size(self.h, "h")?,
                r: size(self.r, "r")?,
            },
            "clipped" => Shape::Clipped {
                x,
                y,
                w: size(self.w, "w")?,
                h: size(self.h, "h")?,
                cut: size(self.r, "r")?,
            },
            other => return Err(DbError::Corrupt(format!("unknown shape {other:?}"))),
        };
        let fill = match (self.zone, self.fixed_hex) {
            (Some(zone), None) => Fill::Zone(zone),
            (None, Some(hex)) => Fill::Fixed(hex_from_sql(&hex)?),
            _ => {
                return Err(DbError::Corrupt(
                    "piece needs a zone or a fixed color".into(),
                ));
            }
        };
        Ok(Piece {
            label: self.label,
            shape,
            fill,
            ring: self.ring.map(coord).transpose()?,
        })
    }
}

/// How a shape is spread over the `pieces` columns (see the schema comment).
struct ShapeColumns {
    shape: &'static str,
    x: u32,
    y: u32,
    w: Option<u32>,
    h: Option<u32>,
    r: Option<u32>,
    side: Option<&'static str>,
}

impl ShapeColumns {
    fn of(shape: &Shape) -> ShapeColumns {
        let boxed = |shape, x, y, w, h, side: Option<Side>| ShapeColumns {
            shape,
            x,
            y,
            w: Some(w),
            h: Some(h),
            r: None,
            side: side.map(Side::to_sql),
        };
        match *shape {
            Shape::Rect { x, y, w, h } => boxed("rect", x, y, w, h, None),
            Shape::RoundedEnd { x, y, w, h, end } => boxed("rounded_end", x, y, w, h, Some(end)),
            Shape::Triangle { x, y, w, h, points } => boxed("triangle", x, y, w, h, Some(points)),
            Shape::Circle { cx, cy, r } => ShapeColumns {
                shape: "circle",
                x: cx,
                y: cy,
                w: None,
                h: None,
                r: Some(r),
                side: None,
            },
            Shape::RoundedRect { x, y, w, h, r } => ShapeColumns {
                r: Some(r),
                ..boxed("rounded_rect", x, y, w, h, None)
            },
            Shape::Clipped { x, y, w, h, cut } => ShapeColumns {
                r: Some(cut),
                ..boxed("clipped", x, y, w, h, None)
            },
        }
    }
}

/// A `components` row, with its parts' names from joins.
#[derive(FromRow)]
struct ComponentRow {
    id: i64,
    template_id: i64,
    design_id: Option<i64>,
    label: String,
    kind: String,
    at: i64,
    length: Option<i64>,
    end_style: Option<String>,
    half: Option<String>,
    count: Option<i64>,
    split_at: Option<i64>,
    part: Option<String>,
    part_b: Option<String>,
    metal: Option<String>,
    metal_hex: Option<String>,
}

impl ComponentRow {
    /// `designs`: the maker's designs by id; `slots`: each custom
    /// component's (slot, part) by component id.
    fn into_model(
        self,
        designs: &HashMap<i64, CustomDesign>,
        slots: &mut HashMap<i64, Vec<(String, String)>>,
    ) -> Result<Placed> {
        let number = |v: Option<i64>, col| needed(v, col).and_then(coord);
        let part = || needed(self.part.clone(), "part");
        let metal = || match (&self.metal, &self.metal_hex) {
            (Some(zone), None) => Ok(Fill::Zone(zone.clone())),
            (None, Some(hex)) => Ok(Fill::Fixed(hex_from_sql(hex)?)),
            _ => Err(DbError::Corrupt("component without its hardware".into())),
        };
        let component = match self.kind.as_str() {
            "strap" => Component::Strap {
                length: number(self.length, "length")?,
                end: StrapEnd::from_sql(&needed(self.end_style.clone(), "end_style")?)?,
                part: part()?,
                split: match (self.split_at, &self.part_b) {
                    (Some(at), Some(b)) => Some(Split {
                        at: coord(at)?,
                        part: b.clone(),
                    }),
                    _ => None,
                },
            },
            "classic_buckle" => Component::ClassicBuckle { hardware: metal()? },
            "quick_release" => Component::QuickRelease {
                half: Half::from_sql(&needed(self.half.clone(), "half")?)?,
                hardware: metal()?,
            },
            "d_ring" => Component::DRing { hardware: metal()? },
            "keeper" => Component::Keeper { part: part()? },
            "nameplate" => Component::Nameplate {
                part: part()?,
                hardware: metal()?,
            },
            "tip_overlay" => Component::TipOverlay {
                length: number(self.length, "length")?,
                part: part()?,
                hardware: metal()?,
            },
            "fi_mount" => Component::FiMount {
                keeper_a: part()?,
                keeper_b: needed(self.part_b.clone(), "part_b")?,
                hardware: metal()?,
            },
            "rivet" => Component::Rivet { hardware: metal()? },
            "hole_row" => Component::HoleRow {
                count: number(self.count, "count")?,
            },
            "clip" => Component::Clip { hardware: metal()? },
            "handle" => Component::Handle { part: part()? },
            "custom" => Component::Custom {
                design: needed(self.design_id, "design_id").and_then(|id| {
                    designs
                        .get(&id)
                        .cloned()
                        .ok_or_else(|| DbError::Corrupt(format!("no design #{id}")))
                })?,
                slots: slots.remove(&self.id).unwrap_or_default(),
            },
            other => return Err(DbError::Corrupt(format!("unknown component {other:?}"))),
        };
        Ok(Placed {
            label: self.label,
            at: coord(self.at)?,
            component,
        })
    }
}

/// How a component is spread over the `components` columns. Parts are
/// still names here; `insert_parts` turns them into zone ids.
#[derive(Default)]
struct ComponentColumns<'a> {
    kind: &'static str,
    length: Option<u32>,
    end_style: Option<&'static str>,
    half: Option<&'static str>,
    count: Option<u32>,
    split_at: Option<u32>,
    part: Option<&'a str>,
    part_b: Option<&'a str>,
    metal: Option<&'a Fill>,
    /// A custom component's design name and (slot, part) pairs.
    design: Option<&'a str>,
    slots: &'a [(String, String)],
}

impl<'a> ComponentColumns<'a> {
    fn of(component: &'a Component) -> ComponentColumns<'a> {
        let kind = |kind| ComponentColumns {
            kind,
            ..ComponentColumns::default()
        };
        match component {
            Component::Strap {
                length,
                end,
                part,
                split,
            } => ComponentColumns {
                length: Some(*length),
                end_style: Some(end.to_sql()),
                part: Some(part),
                split_at: split.as_ref().map(|s| s.at),
                part_b: split.as_ref().map(|s| s.part.as_str()),
                ..kind("strap")
            },
            Component::ClassicBuckle { hardware } => ComponentColumns {
                metal: Some(hardware),
                ..kind("classic_buckle")
            },
            Component::QuickRelease { half, hardware } => ComponentColumns {
                half: Some(half.to_sql()),
                metal: Some(hardware),
                ..kind("quick_release")
            },
            Component::DRing { hardware } => ComponentColumns {
                metal: Some(hardware),
                ..kind("d_ring")
            },
            Component::Keeper { part } => ComponentColumns {
                part: Some(part),
                ..kind("keeper")
            },
            Component::Nameplate { part, hardware } => ComponentColumns {
                part: Some(part),
                metal: Some(hardware),
                ..kind("nameplate")
            },
            Component::TipOverlay {
                length,
                part,
                hardware,
            } => ComponentColumns {
                length: Some(*length),
                part: Some(part),
                metal: Some(hardware),
                ..kind("tip_overlay")
            },
            Component::FiMount {
                keeper_a,
                keeper_b,
                hardware,
            } => ComponentColumns {
                part: Some(keeper_a),
                part_b: Some(keeper_b),
                metal: Some(hardware),
                ..kind("fi_mount")
            },
            Component::Rivet { hardware } => ComponentColumns {
                metal: Some(hardware),
                ..kind("rivet")
            },
            Component::HoleRow { count } => ComponentColumns {
                count: Some(*count),
                ..kind("hole_row")
            },
            Component::Clip { hardware } => ComponentColumns {
                metal: Some(hardware),
                ..kind("clip")
            },
            Component::Handle { part } => ComponentColumns {
                part: Some(part),
                ..kind("handle")
            },
            Component::Custom { design, slots } => ComponentColumns {
                design: Some(&design.name),
                slots,
                ..kind("custom")
            },
        }
    }
}

/// A photo row: (id, content type) for a known swatch.
fn photo_from_row((id, mime): (i64, String), swatch: SwatchId) -> Result<Photo> {
    let image_type = ImageType::from_mime(&mime)
        .ok_or_else(|| DbError::Corrupt(format!("unknown photo type {mime:?}")))?;
    Ok(Photo {
        id: PhotoId(id),
        swatch,
        image_type,
    })
}

/// Exactly one result for a "get by id", else NotFound.
fn exactly_one<T>(found: Vec<T>, what: &'static str, id: i64) -> Result<T> {
    found
        .into_iter()
        .next()
        .ok_or(DbError::NotFound { what, id })
}

/// Group `(owner id, item)` pairs into a map of lists, keeping their order.
fn group<T>(rows: impl IntoIterator<Item = (i64, T)>) -> HashMap<i64, Vec<T>> {
    let mut map: HashMap<i64, Vec<T>> = HashMap::new();
    for (owner, item) in rows {
        map.entry(owner).or_default().push(item);
    }
    map
}

// ---------------------------------------------------------------------------
// The repository
// ---------------------------------------------------------------------------

/// The app's handle on the database. Cloning it is cheap (the pool inside is
/// shared), which is what the web server will need.
#[derive(Clone)]
pub struct Repository {
    pool: SqlitePool,
}

impl Repository {
    /// Open the database at `url` (e.g. `"sqlite:visualizer.db"`), creating
    /// the file if needed, and run any migrations it hasn't seen yet.
    pub async fn connect(url: &str) -> Result<Self> {
        let options = SqliteConnectOptions::from_str(url)?
            .create_if_missing(true)
            // SQLite ignores REFERENCES unless this is switched on for each
            // connection. (sqlx does it by default; we say it out loud.)
            .foreign_keys(true)
            // Write-ahead logging: readers don't block the writer, which
            // matters once the web server handles requests side by side.
            .journal_mode(SqliteJournalMode::Wal);
        let pool = SqlitePoolOptions::new().connect_with(options).await?;
        Self::migrate(pool).await
    }

    /// A fresh, empty database that lives only in memory, for tests.
    pub async fn in_memory() -> Result<Self> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        // Every in-memory connection is its own separate database, so the pool
        // must hold exactly one connection and never close it.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await?;
        Self::migrate(pool).await
    }

    async fn migrate(pool: SqlitePool) -> Result<Self> {
        MIGRATOR.run(&pool).await.map_err(sqlx::Error::from)?;
        Ok(Self { pool })
    }

    /// True once there's any palette or template. Used to add the example
    /// data only to a brand-new database (never again once it's cleared out).
    pub async fn has_data(&self) -> Result<bool> {
        let found: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM palettes) OR EXISTS (SELECT 1 FROM templates)",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(found)
    }

    // -- Palettes ------------------------------------------------------------

    /// A new palette with its swatches (in their order), all or nothing.
    pub async fn create_palette(&self, palette: &Palette) -> Result<PaletteId> {
        let name = trimmed(&palette.name, || "Give the palette a name.".into())?;
        let mut tx = self.pool.begin().await?;
        // RETURNING hands back the id SQLite just assigned.
        let id: i64 = sqlx::query_scalar("INSERT INTO palettes (name) VALUES (?) RETURNING id")
            .bind(name)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| duplicate(e, "palette", name))?;
        for swatch in &palette.swatches {
            insert_swatch(&mut tx, id, swatch).await?;
        }
        tx.commit().await?;
        Ok(PaletteId(id))
    }

    pub async fn get_palette(&self, id: PaletteId) -> Result<Saved<PaletteId, Palette>> {
        exactly_one(self.load_palettes(Some(id)).await?, "palette", id.0)
    }

    /// All palettes, by name, each with its swatches in the maker's order.
    pub async fn list_palettes(&self) -> Result<Vec<Saved<PaletteId, Palette>>> {
        self.load_palettes(None).await
    }

    /// Shared by `get_palette` (one id) and `list_palettes` (`None` = all).
    /// `WHERE ?1 IS NULL OR id = ?1` matches every row when no id is given.
    async fn load_palettes(
        &self,
        only: Option<PaletteId>,
    ) -> Result<Vec<Saved<PaletteId, Palette>>> {
        let only = only.map(|id| id.0);
        // A read transaction makes both queries see the same snapshot.
        let mut tx = self.pool.begin().await?;
        let palettes: Vec<(i64, String)> = sqlx::query_as(
            "SELECT id, name FROM palettes WHERE ?1 IS NULL OR id = ?1 ORDER BY name, id",
        )
        .bind(only)
        .fetch_all(&mut *tx)
        .await?;
        let swatches: Vec<SwatchRow> = sqlx::query_as(
            "SELECT id, palette_id, name, hex, availability FROM swatches
             WHERE ?1 IS NULL OR palette_id = ?1
             ORDER BY palette_id, position, id",
        )
        .bind(only)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut swatches = group(
            swatches
                .into_iter()
                .map(|row| Ok((row.palette_id, row.into_model()?)))
                .collect::<Result<Vec<_>>>()?,
        );
        Ok(palettes
            .into_iter()
            .map(|(id, name)| Saved {
                id: PaletteId(id),
                item: Palette {
                    name,
                    swatches: swatches.remove(&id).unwrap_or_default(),
                },
            })
            .collect())
    }

    pub async fn rename_palette(&self, id: PaletteId, name: &str) -> Result<()> {
        let name = trimmed(name, || "Give the palette a name.".into())?;
        let done = sqlx::query("UPDATE palettes SET name = ? WHERE id = ?")
            .bind(name)
            .bind(id.0)
            .execute(&self.pool)
            .await
            .map_err(|e| duplicate(e, "palette", name))?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound {
                what: "palette",
                id: id.0,
            });
        }
        Ok(())
    }

    /// Deletes the palette and its swatches; refused while a zone offers it.
    pub async fn delete_palette(&self, id: PaletteId) -> Result<()> {
        let done = sqlx::query("DELETE FROM palettes WHERE id = ?")
            .bind(id.0)
            .execute(&self.pool)
            .await
            .map_err(|e| in_use(e, "palette", id.0))?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound {
                what: "palette",
                id: id.0,
            });
        }
        Ok(())
    }

    // -- Swatches ------------------------------------------------------------
    // One swatch at a time, so each keeps its id while the maker edits the
    // palette (photos will attach to swatch ids in M3).

    /// A palette's swatches with their ids, in order: for the maker's pages.
    pub async fn list_swatches(&self, palette: PaletteId) -> Result<Vec<Saved<SwatchId, Swatch>>> {
        let rows: Vec<SwatchRow> = sqlx::query_as(
            "SELECT id, palette_id, name, hex, availability FROM swatches
             WHERE palette_id = ? ORDER BY position, id",
        )
        .bind(palette.0)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(Saved {
                    id: SwatchId(row.id),
                    item: row.into_model()?,
                })
            })
            .collect()
    }

    /// Adds a swatch at the end of the palette.
    pub async fn add_swatch(&self, palette: PaletteId, swatch: &Swatch) -> Result<SwatchId> {
        let mut conn = self.pool.acquire().await?;
        insert_swatch(&mut conn, palette.0, swatch)
            .await
            .map(SwatchId)
    }

    pub async fn update_swatch(&self, id: SwatchId, swatch: &Swatch) -> Result<()> {
        let name = trimmed(&swatch.name, || "Give the color a name.".into())?;
        let done =
            sqlx::query("UPDATE swatches SET name = ?, hex = ?, availability = ? WHERE id = ?")
                .bind(name)
                .bind(swatch.hex.as_str())
                .bind(swatch.availability.to_sql())
                .bind(id.0)
                .execute(&self.pool)
                .await
                .map_err(|e| duplicate(e, "color", name))?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound {
                what: "color",
                id: id.0,
            });
        }
        Ok(())
    }

    /// One swatch, and the palette it belongs to (for the edit page).
    pub async fn get_swatch(&self, id: SwatchId) -> Result<(PaletteId, Saved<SwatchId, Swatch>)> {
        let row: Option<SwatchRow> = sqlx::query_as(
            "SELECT id, palette_id, name, hex, availability FROM swatches WHERE id = ?",
        )
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?;
        let row = row.ok_or(DbError::NotFound {
            what: "color",
            id: id.0,
        })?;
        let palette = PaletteId(row.palette_id);
        Ok((
            palette,
            Saved {
                id,
                item: row.into_model()?,
            },
        ))
    }

    pub async fn delete_swatch(&self, id: SwatchId) -> Result<()> {
        let done = sqlx::query("DELETE FROM swatches WHERE id = ?")
            .bind(id.0)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound {
                what: "color",
                id: id.0,
            });
        }
        Ok(())
    }

    // -- Photos of swatches ----------------------------------------------------
    // Only the records: the files are the web layer's job (via
    // `photos::PhotoStore`), so the database never touches files.

    /// Records a new photo for a swatch, replacing the one it had (one photo
    /// per swatch). Returns the new photo and the replaced one, whose files
    /// the caller removes. In one transaction, so a swatch never has two.
    pub async fn replace_photo(
        &self,
        swatch: SwatchId,
        image_type: ImageType,
    ) -> Result<(Photo, Option<Photo>)> {
        let mut tx = self.pool.begin().await?;
        let old: Option<(i64, String)> =
            sqlx::query_as("SELECT id, content_type FROM photos WHERE swatch_id = ?")
                .bind(swatch.0)
                .fetch_optional(&mut *tx)
                .await?;
        let old = old.map(|row| photo_from_row(row, swatch)).transpose()?;
        sqlx::query("DELETE FROM photos WHERE swatch_id = ?")
            .bind(swatch.0)
            .execute(&mut *tx)
            .await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO photos (swatch_id, content_type) VALUES (?, ?) RETURNING id",
        )
        .bind(swatch.0)
        .bind(image_type.mime())
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_foreign_key_violation() => DbError::NotFound {
                what: "color",
                id: swatch.0,
            },
            _ => DbError::Sqlx(e),
        })?;
        tx.commit().await?;
        Ok((
            Photo {
                id: PhotoId(id),
                swatch,
                image_type,
            },
            old,
        ))
    }

    pub async fn get_photo(&self, id: PhotoId) -> Result<Photo> {
        let row: Option<(i64, i64, String)> =
            sqlx::query_as("SELECT id, swatch_id, content_type FROM photos WHERE id = ?")
                .bind(id.0)
                .fetch_optional(&self.pool)
                .await?;
        let (id, swatch, mime) = row.ok_or(DbError::NotFound {
            what: "photo",
            id: id.0,
        })?;
        photo_from_row((id, mime), SwatchId(swatch))
    }

    /// The swatch's photo, if it has one.
    pub async fn photo_of(&self, swatch: SwatchId) -> Result<Option<Photo>> {
        let row: Option<(i64, String)> =
            sqlx::query_as("SELECT id, content_type FROM photos WHERE swatch_id = ?")
                .bind(swatch.0)
                .fetch_optional(&self.pool)
                .await?;
        row.map(|row| photo_from_row(row, swatch)).transpose()
    }

    /// Photos of every swatch in a palette: for its page, and to remove the
    /// files when the palette is deleted.
    pub async fn photos_in_palette(&self, palette: PaletteId) -> Result<Vec<Photo>> {
        let rows: Vec<(i64, i64, String)> = sqlx::query_as(
            "SELECT p.id, p.swatch_id, p.content_type
             FROM photos p JOIN swatches s ON s.id = p.swatch_id
             WHERE s.palette_id = ? ORDER BY p.id",
        )
        .bind(palette.0)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(id, swatch, mime)| photo_from_row((id, mime), SwatchId(swatch)))
            .collect()
    }

    pub async fn delete_photo(&self, id: PhotoId) -> Result<()> {
        let done = sqlx::query("DELETE FROM photos WHERE id = ?")
            .bind(id.0)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound {
                what: "photo",
                id: id.0,
            });
        }
        Ok(())
    }

    // -- Templates -----------------------------------------------------------

    /// A new template with its zones and pieces, all or nothing.
    pub async fn create_template(&self, template: &Template) -> Result<TemplateId> {
        let mut tx = self.pool.begin().await?;
        let id = insert_template(&mut tx, template).await?;
        tx.commit().await?;
        Ok(TemplateId(id))
    }

    /// A new component design (M4g): a template drawn at `width`, all or
    /// nothing. See migration 0005.
    pub async fn create_design(&self, design: &Template, width: StrapWidth) -> Result<TemplateId> {
        let mut tx = self.pool.begin().await?;
        let id = insert_template(&mut tx, design).await?;
        sqlx::query("INSERT INTO component_designs (template_id, strap_width) VALUES (?, ?)")
            .bind(id)
            .bind(width.to_sql())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(TemplateId(id))
    }

    /// The strap width a component design is drawn at; None when `id` is a
    /// template, not a design.
    pub async fn design_width(&self, id: TemplateId) -> Result<Option<StrapWidth>> {
        let width: Option<String> =
            sqlx::query_scalar("SELECT strap_width FROM component_designs WHERE template_id = ?")
                .bind(id.0)
                .fetch_optional(&self.pool)
                .await?;
        width.map(|w| StrapWidth::from_sql(&w)).transpose()
    }

    /// Draw a design at another strap width (its shapes stay as they are).
    pub async fn set_design_width(&self, id: TemplateId, width: StrapWidth) -> Result<()> {
        let done =
            sqlx::query("UPDATE component_designs SET strap_width = ? WHERE template_id = ?")
                .bind(width.to_sql())
                .bind(id.0)
                .execute(&self.pool)
                .await?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound {
                what: "component design",
                id: id.0,
            });
        }
        Ok(())
    }

    /// A template or a component design.
    pub async fn get_template(&self, id: TemplateId) -> Result<Saved<TemplateId, Template>> {
        exactly_one(self.load_templates(Some(id), None).await?, "template", id.0)
    }

    /// All templates (not component designs), by name.
    pub async fn list_templates(&self) -> Result<Vec<Saved<TemplateId, Template>>> {
        self.load_templates(None, Some(false)).await
    }

    /// All component designs, by name, with the width each is drawn at.
    pub async fn list_designs(&self) -> Result<Vec<(Saved<TemplateId, Template>, StrapWidth)>> {
        let designs = self.load_templates(None, Some(true)).await?;
        let widths: Vec<(i64, String)> =
            sqlx::query_as("SELECT template_id, strap_width FROM component_designs")
                .fetch_all(&self.pool)
                .await?;
        designs
            .into_iter()
            .map(|saved| {
                let width = widths
                    .iter()
                    .find(|(id, _)| *id == saved.id.0)
                    .ok_or_else(|| DbError::Corrupt("design without a width".into()))?;
                Ok((saved, StrapWidth::from_sql(&width.1)?))
            })
            .collect()
    }

    /// Every design as a template's component sees it, by id.
    async fn custom_designs(&self) -> Result<HashMap<i64, CustomDesign>> {
        Ok(self
            .list_designs()
            .await?
            .into_iter()
            .map(|(saved, width)| {
                let design = CustomDesign {
                    name: saved.item.name.clone(),
                    drawn_at: width,
                    drawing: Box::new(saved.item),
                };
                (saved.id.0, design)
            })
            .collect())
    }

    /// Every design, ready to place on a template (the editor's tray).
    pub async fn list_custom_designs(&self) -> Result<Vec<CustomDesign>> {
        let mut designs: Vec<_> = self.custom_designs().await?.into_values().collect();
        designs.sort_by_key(|d| d.name.to_lowercase());
        Ok(designs)
    }

    /// The names of the templates that use design `id`.
    pub async fn templates_using_design(&self, id: TemplateId) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT t.name FROM components c JOIN templates t ON t.id = c.template_id
             WHERE c.design_id = ? ORDER BY t.name",
        )
        .bind(id.0)
        .fetch_all(&self.pool)
        .await?)
    }

    /// `designs`: Some(true) only component designs, Some(false) only
    /// templates, None both.
    async fn load_templates(
        &self,
        only: Option<TemplateId>,
        designs: Option<bool>,
    ) -> Result<Vec<Saved<TemplateId, Template>>> {
        let only = only.map(|id| id.0);
        let mut tx = self.pool.begin().await?;
        let templates: Vec<(i64, String, i64, i64)> = sqlx::query_as(
            "SELECT id, name, width, height FROM templates t
             WHERE (?1 IS NULL OR id = ?1)
               AND (?2 IS NULL OR ?2 = EXISTS (
                     SELECT 1 FROM component_designs d WHERE d.template_id = t.id))
             ORDER BY name, id",
        )
        .bind(only)
        .bind(designs)
        .fetch_all(&mut *tx)
        .await?;
        // Zones come with their palette's NAME (a JOIN), since the model
        // refers to palettes by name.
        let zones: Vec<(i64, String, String)> = sqlx::query_as(
            "SELECT z.template_id, z.name, p.name
             FROM zones z JOIN palettes p ON p.id = z.palette_id
             WHERE ?1 IS NULL OR z.template_id = ?1
             ORDER BY z.template_id, z.position",
        )
        .bind(only)
        .fetch_all(&mut *tx)
        .await?;
        let builds: Vec<(i64, String, String, i64, i64)> = sqlx::query_as(
            "SELECT template_id, strap_width, axis, origin_x, origin_y FROM builds
             WHERE ?1 IS NULL OR template_id = ?1",
        )
        .bind(only)
        .fetch_all(&mut *tx)
        .await?;
        // Each part column comes back as its zone's name (LEFT JOINs: most
        // components use only some of them).
        let components: Vec<ComponentRow> = sqlx::query_as(
            "SELECT c.id, c.template_id, c.design_id, c.label, c.kind, c.at, c.length,
                    c.end_style, c.half, c.count, c.split_at, a.name AS part,
                    b.name AS part_b, m.name AS metal, c.metal_hex
             FROM components c
                  LEFT JOIN zones a ON a.id = c.part_zone_id
                  LEFT JOIN zones b ON b.id = c.part_b_zone_id
                  LEFT JOIN zones m ON m.id = c.metal_zone_id
             WHERE ?1 IS NULL OR c.template_id = ?1
             ORDER BY c.template_id, c.position",
        )
        .bind(only)
        .fetch_all(&mut *tx)
        .await?;
        // Which part fills each slot of a custom component (M4g-2).
        let slot_rows: Vec<(i64, String, String)> = sqlx::query_as(
            "SELECT s.component_id, s.slot, z.name
             FROM component_slots s JOIN zones z ON z.id = s.zone_id
             WHERE ?1 IS NULL OR s.template_id = ?1
             ORDER BY s.component_id, s.rowid",
        )
        .bind(only)
        .fetch_all(&mut *tx)
        .await?;
        // LEFT JOIN: fixed-color pieces have no zone, and must still come back.
        let pieces: Vec<PieceRow> = sqlx::query_as(
            "SELECT pc.template_id, pc.label, pc.shape, pc.x, pc.y, pc.w, pc.h, pc.r,
                    pc.side, z.name AS zone, pc.fixed_hex, pc.ring
             FROM pieces pc LEFT JOIN zones z ON z.id = pc.zone_id
             WHERE ?1 IS NULL OR pc.template_id = ?1
             ORDER BY pc.template_id, pc.position",
        )
        .bind(only)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut zones = group(
            zones
                .into_iter()
                .map(|(template, name, palette)| (template, Zone { name, palette })),
        );
        let mut pieces = group(
            pieces
                .into_iter()
                .map(|row| Ok((row.template_id, row.into_model()?)))
                .collect::<Result<Vec<_>>>()?,
        );
        // Only the components of the templates asked for (the query above
        // reads every template's when `only` is None).
        let loaded: std::collections::HashSet<i64> = templates.iter().map(|t| t.0).collect();
        let components: Vec<ComponentRow> = components
            .into_iter()
            .filter(|c| loaded.contains(&c.template_id))
            .collect();
        // The maker's designs, only when a component uses one. Designs are
        // never built from components themselves, so this goes one level deep.
        let designs = if components.iter().any(|c| c.design_id.is_some()) {
            Box::pin(self.custom_designs()).await?
        } else {
            HashMap::new()
        };
        let mut slots = group(
            slot_rows
                .into_iter()
                .map(|(component, slot, part)| (component, (slot, part))),
        );
        let mut components = group(
            components
                .into_iter()
                .map(|row| Ok((row.template_id, row.into_model(&designs, &mut slots)?)))
                .collect::<Result<Vec<_>>>()?,
        );
        let mut builds: HashMap<i64, Build> = builds
            .into_iter()
            .map(|(template, width, axis, x, y)| {
                Ok((
                    template,
                    Build {
                        width: StrapWidth::from_sql(&width)?,
                        axis: Axis::from_sql(&axis)?,
                        origin: (coord(x)?, coord(y)?),
                        components: components.remove(&template).unwrap_or_default(),
                    },
                ))
            })
            .collect::<Result<_>>()?;
        templates
            .into_iter()
            .map(|(id, name, width, height)| {
                Ok(Saved {
                    id: TemplateId(id),
                    item: Template {
                        name,
                        width: coord(width)?,
                        height: coord(height)?,
                        zones: zones.remove(&id).unwrap_or_default(),
                        build: builds.remove(&id),
                        pieces: pieces.remove(&id).unwrap_or_default(),
                    },
                })
            })
            .collect()
    }

    /// Saves new contents for a template: name, canvas, and its zones and
    /// pieces (replaced, see the module notes). All or nothing.
    pub async fn update_template(&self, id: TemplateId, template: &Template) -> Result<()> {
        let name = template_name(template)?;
        let mut tx = self.pool.begin().await?;
        let done = sqlx::query("UPDATE templates SET name = ?, width = ?, height = ? WHERE id = ?")
            .bind(name)
            .bind(template.width)
            .bind(template.height)
            .bind(id.0)
            .execute(&mut *tx)
            .await
            .map_err(|e| duplicate(e, "template or component", name))?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound {
                what: "template",
                id: id.0,
            });
        }
        // Pieces and components first: they point at zones, which refuse to
        // go while used. Deleting the build deletes its components (CASCADE).
        sqlx::query("DELETE FROM pieces WHERE template_id = ?")
            .bind(id.0)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM builds WHERE template_id = ?")
            .bind(id.0)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM zones WHERE template_id = ?")
            .bind(id.0)
            .execute(&mut *tx)
            .await?;
        insert_parts(&mut tx, id.0, template).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Deletes a template; its zones and pieces go with it (CASCADE). A
    /// component design that a template uses is refused (`InUse`).
    pub async fn delete_template(&self, id: TemplateId) -> Result<()> {
        let done = sqlx::query("DELETE FROM templates WHERE id = ?")
            .bind(id.0)
            .execute(&self.pool)
            .await
            .map_err(|e| in_use(e, "component design", id.0))?;
        if done.rows_affected() == 0 {
            return Err(DbError::NotFound {
                what: "template",
                id: id.0,
            });
        }
        Ok(())
    }
}

/// Inserts a template row with its parts; returns its id.
async fn insert_template(tx: &mut SqliteConnection, template: &Template) -> Result<i64> {
    let name = template_name(template)?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO templates (name, width, height) VALUES (?, ?, ?) RETURNING id",
    )
    .bind(name)
    .bind(template.width)
    .bind(template.height)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| duplicate(e, "template or component", name))?;
    insert_parts(tx, id, template).await?;
    Ok(id)
}

/// The template's name, trimmed; refuses what the schema would refuse, but
/// in the maker's words.
fn template_name(template: &Template) -> Result<&str> {
    if template.width == 0 || template.height == 0 {
        return Err(DbError::Invalid(TemplateProblem::EmptyCanvas.to_string()));
    }
    trimmed(&template.name, || TemplateProblem::NoName.to_string())
}

/// Inserts one swatch at the end of its palette; returns its id.
async fn insert_swatch(conn: &mut SqliteConnection, palette: i64, swatch: &Swatch) -> Result<i64> {
    let name = trimmed(&swatch.name, || "Give the color a name.".into())?;
    sqlx::query_scalar(
        "INSERT INTO swatches (palette_id, position, name, hex, availability)
         VALUES (?1,
                 (SELECT COALESCE(MAX(position) + 1, 0) FROM swatches WHERE palette_id = ?1),
                 ?2, ?3, ?4)
         RETURNING id",
    )
    .bind(palette)
    .bind(name)
    .bind(swatch.hex.as_str())
    .bind(swatch.availability.to_sql())
    .fetch_one(conn)
    .await
    .map_err(|e| match e.as_database_error() {
        Some(db) if db.is_foreign_key_violation() => DbError::NotFound {
            what: "palette",
            id: palette,
        },
        _ => duplicate(e, "color", name),
    })
}

/// Inserts a template's zones, then its pieces (which point at the zones).
/// Problems that would otherwise surface as a bare database error (an unknown
/// palette or zone, a repeated zone name) are reported in the maker's words,
/// reusing the template checks' messages.
async fn insert_parts(
    tx: &mut SqliteConnection,
    template_id: i64,
    template: &Template,
) -> Result<()> {
    // Zone name → its new id, to resolve the pieces' `Fill::Zone(name)`.
    let mut zone_ids: Vec<(&str, i64)> = Vec::new();
    for (position, zone) in template.zones.iter().enumerate() {
        let name = trimmed(&zone.name, || TemplateProblem::ZoneWithoutName.to_string())?;
        if zone_ids.iter().any(|(n, _)| same_name(n, name)) {
            return Err(DbError::Invalid(
                TemplateProblem::DuplicateZone(name.into()).to_string(),
            ));
        }
        // `name = ?` compares with the column's NOCASE collation.
        let palette_id: Option<i64> = sqlx::query_scalar("SELECT id FROM palettes WHERE name = ?")
            .bind(zone.palette.trim())
            .fetch_optional(&mut *tx)
            .await?;
        let palette_id = palette_id.ok_or_else(|| {
            DbError::Invalid(
                TemplateProblem::UnknownPalette {
                    zone: name.into(),
                    palette: zone.palette.clone(),
                }
                .to_string(),
            )
        })?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO zones (template_id, position, name, palette_id)
             VALUES (?, ?, ?, ?) RETURNING id",
        )
        .bind(template_id)
        .bind(position as i64)
        .bind(name)
        .bind(palette_id)
        .fetch_one(&mut *tx)
        .await?;
        zone_ids.push((name, id));
    }

    // A zone's new id by name, or the maker-worded problem.
    let zone_id = |zone: &str, user: &str| {
        zone_ids
            .iter()
            .find(|(n, _)| same_name(n, zone))
            .map(|(_, id)| *id)
            .ok_or_else(|| {
                DbError::Invalid(
                    TemplateProblem::UnknownZone {
                        piece: user.to_string(),
                        zone: zone.to_string(),
                    }
                    .to_string(),
                )
            })
    };

    if let Some(build) = &template.build {
        sqlx::query(
            "INSERT INTO builds (template_id, strap_width, axis, origin_x, origin_y)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(template_id)
        .bind(build.width.to_sql())
        .bind(build.axis.to_sql())
        .bind(build.origin.0)
        .bind(build.origin.1)
        .execute(&mut *tx)
        .await?;
        for (position, placed) in build.components.iter().enumerate() {
            let c = ComponentColumns::of(&placed.component);
            let label = placed.label.trim();
            let part = c.part.map(|z| zone_id(z, label)).transpose()?;
            let part_b = c.part_b.map(|z| zone_id(z, label)).transpose()?;
            let (metal, metal_hex) = match c.metal {
                Some(Fill::Zone(z)) => (Some(zone_id(z, label)?), None),
                Some(Fill::Fixed(hex)) => (None, Some(hex.as_str())),
                None => (None, None),
            };
            let design_id: Option<i64> = match c.design {
                Some(name) => Some(
                    sqlx::query_scalar(
                        "SELECT t.id FROM templates t
                         JOIN component_designs d ON d.template_id = t.id WHERE t.name = ?",
                    )
                    .bind(name)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        DbError::Invalid(format!("The component \"{name}\" no longer exists."))
                    })?,
                ),
                None => None,
            };
            let component_id: i64 = sqlx::query_scalar(
                "INSERT INTO components
                     (template_id, position, label, kind, at, length, end_style, half, count,
                      split_at, part_zone_id, part_b_zone_id, metal_zone_id, metal_hex,
                      design_id)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
            )
            .bind(template_id)
            .bind(position as i64)
            .bind(label)
            .bind(c.kind)
            .bind(placed.at)
            .bind(c.length)
            .bind(c.end_style)
            .bind(c.half)
            .bind(c.count)
            .bind(c.split_at)
            .bind(part)
            .bind(part_b)
            .bind(metal)
            .bind(metal_hex)
            .bind(design_id)
            .fetch_one(&mut *tx)
            .await?;
            for (slot, part) in c.slots {
                sqlx::query(
                    "INSERT INTO component_slots (component_id, slot, template_id, zone_id)
                     VALUES (?, ?, ?, ?)",
                )
                .bind(component_id)
                .bind(slot.trim())
                .bind(template_id)
                .bind(zone_id(part, label)?)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    for (position, piece) in template.pieces.iter().enumerate() {
        let (zone_id, fixed_hex) = match &piece.fill {
            Fill::Zone(zone) => {
                let id = zone_ids
                    .iter()
                    .find(|(n, _)| same_name(n, zone))
                    .map(|(_, id)| *id)
                    .ok_or_else(|| {
                        DbError::Invalid(
                            TemplateProblem::UnknownZone {
                                piece: piece.label.clone(),
                                zone: zone.clone(),
                            }
                            .to_string(),
                        )
                    })?;
                (Some(id), None)
            }
            Fill::Fixed(hex) => (None, Some(hex.as_str())),
        };
        let c = ShapeColumns::of(&piece.shape);
        sqlx::query(
            "INSERT INTO pieces
                 (template_id, position, label, shape, x, y, w, h, r, side, zone_id, fixed_hex, ring)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(template_id)
        .bind(position as i64)
        .bind(piece.label.trim())
        .bind(c.shape)
        .bind(c.x)
        .bind(c.y)
        .bind(c.w)
        .bind(c.h)
        .bind(c.r)
        .bind(c.side)
        .bind(zone_id)
        .bind(fixed_hex)
        .bind(piece.ring)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests: every query runs against a real (in-memory) SQLite
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    async fn empty() -> Repository {
        Repository::in_memory().await.unwrap()
    }

    async fn seeded() -> Repository {
        let db = empty().await;
        demo::seed(&db).await.unwrap();
        db
    }

    fn items<I, T>(saved: Vec<Saved<I, T>>) -> Vec<T> {
        saved.into_iter().map(|s| s.item).collect()
    }

    async fn count(db: &Repository, table: &str) -> i64 {
        sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
            .fetch_one(&db.pool)
            .await
            .unwrap()
    }

    async fn template_named(db: &Repository, name: &str) -> Saved<TemplateId, Template> {
        db.list_templates()
            .await
            .unwrap()
            .into_iter()
            .find(|t| t.item.name == name)
            .unwrap()
    }

    #[tokio::test]
    async fn new_database_is_empty_until_seeded() {
        let db = empty().await;
        assert!(!db.has_data().await.unwrap());
        demo::seed(&db).await.unwrap();
        assert!(db.has_data().await.unwrap());
    }

    #[tokio::test]
    async fn palettes_come_back_exactly() {
        let db = seeded().await;
        // Sorted by name; the demo already lists "Biothane" before "Hardware finish".
        assert_eq!(items(db.list_palettes().await.unwrap()), demo::palettes());
    }

    #[tokio::test]
    async fn templates_come_back_exactly() {
        let db = seeded().await;
        let mut expected = demo::templates();
        expected.sort_by(|a, b| a.name.cmp(&b.name));
        // Every shape kind, side, zone fill and fixed fill survives the round trip.
        assert_eq!(items(db.list_templates().await.unwrap()), expected);
    }

    #[tokio::test]
    async fn new_shapes_and_rings_come_back_exactly() {
        let db = seeded().await;
        let saved = template_named(&db, "Collar: two tone").await;
        let mut t = saved.item.clone();
        let hardware = Fill::Zone("Hardware".into());
        t.pieces.push(Piece::new(
            "Nameplate",
            Shape::RoundedRect {
                x: 300,
                y: 64,
                w: 60,
                h: 32,
                r: 6,
            },
            Fill::Fixed(Hex::parse("#d9d2c5").unwrap()),
        ));
        t.pieces.push(Piece::new(
            "Fi keeper",
            Shape::Clipped {
                x: 380,
                y: 58,
                w: 50,
                h: 44,
                cut: 8,
            },
            Fill::Zone("Keeper".into()),
        ));
        t.pieces.push(
            Piece::new(
                "D-ring",
                Shape::RoundedEnd {
                    x: 250,
                    y: 50,
                    w: 24,
                    h: 60,
                    end: Side::Right,
                },
                hardware,
            )
            .ring(5),
        );
        db.update_template(saved.id, &t).await.unwrap();
        assert_eq!(db.get_template(saved.id).await.unwrap().item, t);
    }

    #[tokio::test]
    async fn get_by_id_and_not_found() {
        let db = seeded().await;
        let first = db.list_templates().await.unwrap().remove(0);
        assert_eq!(db.get_template(first.id).await.unwrap(), first);
        assert!(matches!(
            db.get_template(TemplateId(999)).await,
            Err(DbError::NotFound {
                what: "template",
                id: 999
            })
        ));
        assert!(matches!(
            db.get_palette(PaletteId(999)).await,
            Err(DbError::NotFound {
                what: "palette",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn update_replaces_zones_and_pieces() {
        let db = seeded().await;
        let saved = template_named(&db, "Leash: two tone").await;

        // Turn it back into a single color leash under a new name, and add
        // a custom shape on top of the components.
        let mut changed = saved.item.clone();
        changed.name = "Leash: plain".into();
        changed.zones.retain(|z| z.name != "Tip");
        let build = changed.build.as_mut().unwrap();
        build.components.retain(|p| p.label != "Tip");
        changed.pieces.push(Piece::new(
            "Tag",
            Shape::Circle {
                cx: 40,
                cy: 40,
                r: 8,
            },
            Fill::Zone("Hardware".into()),
        ));
        db.update_template(saved.id, &changed).await.unwrap();

        assert_eq!(db.get_template(saved.id).await.unwrap().item, changed);
        // The old rows are gone, not left behind.
        assert_eq!(
            count(&db, "zones").await,
            demo::templates()
                .iter()
                .map(|t| t.zones.len() as i64)
                .sum::<i64>()
                - 1
        );
        let components: usize = demo::templates()
            .iter()
            .map(|t| t.build.as_ref().map_or(0, |b| b.components.len()))
            .sum();
        assert_eq!(count(&db, "components").await, components as i64 - 1);
        assert_eq!(count(&db, "pieces").await, 1, "just the custom one");
    }

    #[tokio::test]
    async fn deleting_a_template_takes_its_zones_and_pieces() {
        let db = seeded().await;
        for t in db.list_templates().await.unwrap() {
            db.delete_template(t.id).await.unwrap();
        }
        assert_eq!(count(&db, "zones").await, 0);
        assert_eq!(count(&db, "pieces").await, 0);
        assert_eq!(count(&db, "builds").await, 0);
        assert_eq!(count(&db, "components").await, 0);
        assert_eq!(count(&db, "palettes").await, 2, "palettes stay");
        assert!(matches!(
            db.delete_template(TemplateId(1)).await,
            Err(DbError::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn a_palette_in_use_cannot_be_deleted() {
        let db = seeded().await;
        let hardware = db.list_palettes().await.unwrap().remove(1);
        assert_eq!(hardware.item.name, demo::HARDWARE);
        assert!(matches!(
            db.delete_palette(hardware.id).await,
            Err(DbError::InUse {
                what: "palette",
                ..
            })
        ));

        // An unused one goes, with its swatches.
        let before = count(&db, "swatches").await;
        let spare = Palette {
            name: "Neon".into(),
            swatches: vec![Swatch::new("Volt", "#d4ff00").unwrap()],
        };
        let id = db.create_palette(&spare).await.unwrap();
        db.delete_palette(id).await.unwrap();
        assert_eq!(count(&db, "swatches").await, before);
    }

    #[tokio::test]
    async fn names_are_unique_ignoring_case() {
        let db = seeded().await;
        let palette = Palette {
            name: " biothane ".into(),
            swatches: vec![],
        };
        assert!(matches!(
            db.create_palette(&palette).await,
            Err(DbError::Duplicate { what: "palette", name }) if name == "biothane"
        ));

        let mut copy = demo::templates().remove(0);
        copy.name = "LEASH: SINGLE COLOR".into();
        assert!(matches!(
            db.create_template(&copy).await,
            Err(DbError::Duplicate {
                what: "template or component",
                ..
            })
        ));

        let biothane = db.list_palettes().await.unwrap().remove(0).id;
        assert!(matches!(
            db.add_swatch(biothane, &Swatch::new("juniper", "#000").unwrap())
                .await,
            Err(DbError::Duplicate { what: "color", .. })
        ));
        // The same name in ANOTHER palette is fine ("Black" strap vs. black hardware).
        let hardware = db.list_palettes().await.unwrap().remove(1).id;
        db.add_swatch(hardware, &Swatch::new("Juniper", "#000").unwrap())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn bad_templates_are_refused_in_words_and_save_nothing() {
        let db = seeded().await;
        let before = count(&db, "templates").await;

        let mut t = demo::templates().remove(1);
        t.name = "New one".into();
        t.zones[0].palette = "Leather".into();
        let err = db.create_template(&t).await.unwrap_err();
        assert_eq!(
            err.to_string(),
            "\"Strap\" takes its colors from \"Leather\", which doesn't exist."
        );

        let mut t = crate::fixtures::leash();
        t.name = "New one".into();
        t.pieces[0].fill = Fill::Zone("Keeper".into());
        let err = db.create_template(&t).await.unwrap_err();
        assert_eq!(
            err.to_string(),
            "\"Clip\" uses the part \"Keeper\", which doesn't exist."
        );

        // The same for a component.
        let mut t = demo::templates().remove(1);
        t.name = "Another one".into();
        let tip = &mut t.build.as_mut().unwrap().components[1];
        tip.component.part_names_mut()[0].replace_range(.., "Keeper");
        let err = db.create_template(&t).await.unwrap_err();
        assert_eq!(
            err.to_string(),
            "\"Tip\" uses the part \"Keeper\", which doesn't exist."
        );

        // The template row inserted before the error was rolled back too.
        assert_eq!(count(&db, "templates").await, before);
    }

    #[tokio::test]
    async fn a_swatch_has_at_most_one_photo() {
        let db = seeded().await;
        let biothane = db.list_palettes().await.unwrap().remove(0).id;
        let juniper = db.list_swatches(biothane).await.unwrap()[4].id;
        assert_eq!(db.photo_of(juniper).await.unwrap(), None);

        let (first, replaced) = db.replace_photo(juniper, ImageType::Jpeg).await.unwrap();
        assert_eq!(replaced, None);
        assert_eq!(db.photo_of(juniper).await.unwrap(), Some(first));
        assert_eq!(db.get_photo(first.id).await.unwrap(), first);

        // A new upload replaces it, and hands back the old one to clean up.
        let (second, replaced) = db.replace_photo(juniper, ImageType::Png).await.unwrap();
        assert_eq!(replaced, Some(first));
        assert!(second.id.0 > first.id.0, "ids are never reused");
        assert_eq!(db.photos_in_palette(biothane).await.unwrap(), vec![second]);
        assert!(matches!(
            db.get_photo(first.id).await,
            Err(DbError::NotFound { .. })
        ));

        db.delete_photo(second.id).await.unwrap();
        assert_eq!(db.photo_of(juniper).await.unwrap(), None);
        assert!(matches!(
            db.replace_photo(SwatchId(999), ImageType::Jpeg).await,
            Err(DbError::NotFound { what: "color", .. })
        ));
    }

    #[tokio::test]
    async fn deleting_a_swatch_or_palette_takes_its_photo_records() {
        let db = seeded().await;
        let spare = Palette {
            name: "Spare".into(),
            swatches: vec![
                Swatch::new("A", "#111111").unwrap(),
                Swatch::new("B", "#222222").unwrap(),
            ],
        };
        let palette = db.create_palette(&spare).await.unwrap();
        let swatches = db.list_swatches(palette).await.unwrap();
        let (a, _) = db
            .replace_photo(swatches[0].id, ImageType::Jpeg)
            .await
            .unwrap();
        db.replace_photo(swatches[1].id, ImageType::Jpeg)
            .await
            .unwrap();

        db.delete_swatch(swatches[0].id).await.unwrap();
        assert!(db.get_photo(a.id).await.is_err());
        db.delete_palette(palette).await.unwrap();
        assert_eq!(count(&db, "photos").await, 0);
    }

    #[tokio::test]
    async fn swatches_keep_their_ids_and_order() {
        let db = seeded().await;
        let hardware = db.list_palettes().await.unwrap().remove(1).id;
        let gold = db
            .add_swatch(hardware, &Swatch::new("Rose gold", "#d8a39d").unwrap())
            .await
            .unwrap();

        let names = |list: Vec<Saved<SwatchId, Swatch>>| -> Vec<String> {
            list.into_iter().map(|s| s.item.name).collect()
        };
        assert_eq!(
            names(db.list_swatches(hardware).await.unwrap()),
            ["Silver", "Brass", "Black", "Rose gold"]
        );

        let mut limited = Swatch::new("Rose gold", "#d8a39d").unwrap();
        limited.availability = Availability::Limited;
        db.update_swatch(gold, &limited).await.unwrap();
        let list = db.list_swatches(hardware).await.unwrap();
        assert_eq!(
            list[3],
            Saved {
                id: gold,
                item: limited
            }
        );

        assert_eq!(
            db.get_swatch(gold).await.unwrap(),
            (hardware, list[3].clone())
        );

        db.delete_swatch(gold).await.unwrap();
        assert_eq!(
            names(db.list_swatches(hardware).await.unwrap()),
            ["Silver", "Brass", "Black"]
        );
        assert!(matches!(
            db.delete_swatch(gold).await,
            Err(DbError::NotFound { .. })
        ));
        assert!(matches!(
            db.add_swatch(PaletteId(999), &Swatch::new("X", "#000").unwrap())
                .await,
            Err(DbError::NotFound {
                what: "palette",
                ..
            })
        ));
    }

    /// The schema's own rules, checked with raw SQL that skips the Rust side.
    #[tokio::test]
    async fn schema_refuses_rows_that_dont_fit() {
        let db = seeded().await;
        let refused = |sql: &'static str| {
            let pool = db.pool.clone();
            async move { sqlx::query(sql).execute(&pool).await.is_err() }
        };
        // Colors must be lowercase #rrggbb.
        assert!(refused("INSERT INTO swatches (palette_id, position, name, hex) VALUES (1, 99, 'A', '#ABCDEF')").await);
        assert!(
            refused(
                "INSERT INTO swatches (palette_id, position, name, hex) VALUES (1, 99, 'A', 'red')"
            )
            .await
        );
        // A piece is a zone OR a fixed color, never both or neither.
        assert!(refused("INSERT INTO pieces (template_id, position, shape, x, y, w, h, zone_id, fixed_hex) VALUES (1, 99, 'rect', 0, 0, 1, 1, 1, '#000000')").await);
        assert!(refused("INSERT INTO pieces (template_id, position, shape, x, y, w, h) VALUES (1, 99, 'rect', 0, 0, 1, 1)").await);
        // Each shape fills exactly its own columns.
        assert!(refused("INSERT INTO pieces (template_id, position, shape, x, y, w, r, fixed_hex) VALUES (1, 99, 'circle', 5, 5, 3, 3, '#000000')").await);
        assert!(refused("INSERT INTO pieces (template_id, position, shape, x, y, w, h, fixed_hex) VALUES (1, 99, 'triangle', 0, 0, 1, 1, '#000000')").await);
        // Rounded rectangles and clipped corners need their corner size (M4e);
        // a ring is never 0 thick.
        assert!(refused("INSERT INTO pieces (template_id, position, shape, x, y, w, h, fixed_hex) VALUES (1, 99, 'rounded_rect', 0, 0, 9, 9, '#000000')").await);
        assert!(refused("INSERT INTO pieces (template_id, position, shape, x, y, w, h, side, r, fixed_hex) VALUES (1, 99, 'clipped', 0, 0, 9, 9, 'top', 2, '#000000')").await);
        assert!(refused("INSERT INTO pieces (template_id, position, shape, x, y, w, h, fixed_hex, ring) VALUES (1, 99, 'rect', 0, 0, 9, 9, '#000000', 0)").await);
        // Components (M4e-3) have what their kind needs; hardware is a part
        // or a fixed color, never both; a split strap has a second part.
        assert!(refused("INSERT INTO components (template_id, position, kind, at, end_style, part_zone_id) VALUES (1, 99, 'strap', 0, 'square', 1)").await, "strap without length");
        assert!(refused("INSERT INTO components (template_id, position, kind, at, length, end_style, part_zone_id, split_at) VALUES (1, 99, 'strap', 0, 9, 'square', 1, 4)").await, "split without part B");
        assert!(refused("INSERT INTO components (template_id, position, kind, at) VALUES (1, 99, 'rivet', 0)").await, "rivet without hardware");
        assert!(refused("INSERT INTO components (template_id, position, kind, at, metal_zone_id, metal_hex) VALUES (1, 99, 'rivet', 0, 1, '#000000')").await, "both");
        assert!(refused("INSERT INTO components (template_id, position, kind, at, count) VALUES (1, 99, 'teapot', 0, 3)").await, "unknown kind");
        assert!(!refused("INSERT INTO components (template_id, position, kind, at, count) VALUES (1, 99, 'hole_row', 0, 3)").await);
        assert!(refused("INSERT INTO builds (template_id, strap_width, axis, origin_x, origin_y) VALUES (2, '7/8', 'vertical', 0, 0)").await, "not a standard width");
        assert!(!refused("INSERT INTO pieces (template_id, position, shape, x, y, w, h, r, fixed_hex, ring) VALUES (1, 98, 'clipped', 0, 0, 9, 9, 2, '#000000', 3)").await);

        // A piece can't borrow a zone from another template (two-column FK).
        let other_templates_zone: i64 = sqlx::query_scalar(
            "SELECT id FROM zones WHERE template_id <> (SELECT MIN(id) FROM templates) LIMIT 1",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        let borrowed = sqlx::query(
            "INSERT INTO pieces (template_id, position, shape, x, y, w, h, zone_id)
             VALUES ((SELECT MIN(id) FROM templates), 99, 'rect', 0, 0, 1, 1, ?)",
        )
        .bind(other_templates_zone)
        .execute(&db.pool)
        .await;
        assert!(
            borrowed
                .unwrap_err()
                .as_database_error()
                .unwrap()
                .is_foreign_key_violation()
        );
    }

    #[tokio::test]
    async fn the_makers_own_components_are_stored_by_link() {
        let db = seeded().await;
        let tri = crate::fixtures::triangle_design();
        let design_id = db.create_design(&tri.drawing, tri.drawn_at).await.unwrap();
        let designs = db.list_custom_designs().await.unwrap();
        assert_eq!(designs, vec![tri.clone()]);

        // Placed on the Fi collar, its slot filled by Strap A.
        let id = TemplateId(5);
        let mut t = db.get_template(id).await.unwrap().item;
        t.build.as_mut().unwrap().components.push(Placed::new(
            "Tri",
            150,
            Component::Custom {
                design: designs[0].clone(),
                slots: vec![("Main".into(), "Strap A".into())],
            },
        ));
        db.update_template(id, &t).await.unwrap();
        assert_eq!(db.get_template(id).await.unwrap().item, t);
        assert_eq!(count(&db, "component_slots").await, 1);
        assert_eq!(
            db.templates_using_design(design_id).await.unwrap(),
            vec![t.name.clone()]
        );

        // Editing the design changes the template: only the link is stored.
        let mut changed = (*tri.drawing).clone();
        changed.pieces[0].shape = Shape::Circle {
            cx: 80,
            cy: 40,
            r: 6,
        };
        db.update_template(design_id, &changed).await.unwrap();
        let again = db.get_template(id).await.unwrap().item;
        let Component::Custom { design, .. } =
            &again.build.as_ref().unwrap().components[7].component
        else {
            panic!("the custom component");
        };
        assert_eq!(
            design.drawing.pieces[0].shape,
            Shape::Circle {
                cx: 80,
                cy: 40,
                r: 6
            }
        );

        // In use: can't be deleted. Saving the template again (slots replaced
        // with the components) works; once unused, the design can go.
        assert!(matches!(
            db.delete_template(design_id).await,
            Err(DbError::InUse {
                what: "component design",
                ..
            })
        ));
        db.update_template(id, &again).await.unwrap();
        assert_eq!(count(&db, "component_slots").await, 1);
        let mut without = again.clone();
        without.build.as_mut().unwrap().components.pop();
        db.update_template(id, &without).await.unwrap();
        assert_eq!(count(&db, "component_slots").await, 0);
        db.delete_template(design_id).await.unwrap();
    }
}
