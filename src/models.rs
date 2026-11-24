//! Domain models.
//!
//! Four ideas carry the whole app:
//! - A **template** is what the maker draws once: a canvas plus a list of
//!   *pieces* (simple shapes: rectangles, rounded tips, triangles, circles).
//! - A **zone** is a part of the product the customer gets to color, like
//!   "Strap" or "Tip". Several pieces can share one zone (a collar's strap and
//!   its pointed end are one zone), and some pieces have a *fixed* color
//!   instead (holes, stitching), so the customer can't paint them.
//! - A **palette** is a named set of swatches. Each zone takes its colors
//!   from one palette, so a strap offers the biothane colors while the
//!   hardware zone (clip, D-ring, rivets) offers only metal finishes.
//! - A **design** is one customer's choices: which swatch goes in which zone.
//!
//! Single color vs. two tone is therefore not a special case: a single color
//! template has one zone, a two tone template has two.
//!
//! Coordinates are whole numbers in the template's own units (its canvas is
//! `width` × `height`, with y growing downward, like SVG). Whole numbers keep
//! the maker's form simple and make "is it inside the canvas?" checks exact.

use std::collections::BTreeMap;
use std::fmt;

use crate::components::Build;

// ---------------------------------------------------------------------------
// IDs
// ---------------------------------------------------------------------------

// "Newtypes" instead of bare integers, as in Munchiko: the compiler stops us
// passing a swatch id where a template id is expected. The models themselves
// don't carry ids (demo data and tests build them without a database); the
// repository hands back `Saved { id, item }` when an id is needed.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaletteId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SwatchId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TemplateId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PhotoId(pub i64);

/// The record of an uploaded photo of a swatch's real material. The file
/// itself is on disk (see `crate::photos`); the database only knows this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Photo {
    pub id: PhotoId,
    pub swatch: SwatchId,
    pub image_type: crate::photos::ImageType,
}

/// Something loaded from the database, with the id it's stored under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved<I, T> {
    pub id: I,
    pub item: T,
}

// ---------------------------------------------------------------------------
// Colors
// ---------------------------------------------------------------------------

/// An exact color, always stored as lowercase `#rrggbb`.
///
/// Because the only way to make one is [`Hex::parse`], any `Hex` in the
/// program is known to be well-formed, so it's safe to put straight into an
/// SVG `fill="…"` attribute (same idea as Munchiko's `Color::parse_hex`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hex(String);

impl Hex {
    /// Accepts `#rrggbb` or `rrggbb` in any case; also the short `#rgb` form.
    pub fn parse(input: &str) -> Result<Hex, ModelError> {
        let digits = input.trim().trim_start_matches('#');
        let bad = || ModelError::BadHex(input.to_string());
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let full = match digits.len() {
            6 => digits.to_ascii_lowercase(),
            // "#abc" means "#aabbcc"
            3 => digits
                .chars()
                .flat_map(|c| [c, c])
                .collect::<String>()
                .to_ascii_lowercase(),
            _ => return Err(bad()),
        };
        Ok(Hex(format!("#{full}")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Hex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Whether a color can be ordered right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Available,
    /// Still offered, but the customer should check before counting on it.
    Limited,
    /// Shown to the maker, not offered to customers.
    OutOfStock,
}

/// A color the maker sells: a name customers will see, its shade, and
/// whether it's in stock.
///
/// A photo of the real material (for its texture, and to take the hex from
/// the real thing instead of a printed chart) is planned for M3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swatch {
    pub name: String,
    pub hex: Hex,
    pub availability: Availability,
}

impl Swatch {
    /// An available swatch.
    pub fn new(name: &str, hex: &str) -> Result<Swatch, ModelError> {
        Ok(Swatch {
            name: name.trim().to_string(),
            hex: Hex::parse(hex)?,
            availability: Availability::Available,
        })
    }
}

/// A named set of swatches: "Biothane", "Hardware finish".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub name: String,
    pub swatches: Vec<Swatch>,
}

impl Palette {
    pub fn swatch(&self, name: &str) -> Option<&Swatch> {
        self.swatches.iter().find(|s| same_name(&s.name, name))
    }
}

/// The palette with this name, ignoring case.
pub fn find_palette<'a>(palettes: &'a [Palette], name: &str) -> Option<&'a Palette> {
    palettes.iter().find(|p| same_name(&p.name, name))
}

// ---------------------------------------------------------------------------
// Templates
// ---------------------------------------------------------------------------

/// Which side of a shape something points to or is rounded on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// The building blocks a maker can draw with. Each is described by its
/// bounding box (`x`, `y` = top-left corner), except the circle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// A plain rectangle: a strap, a keeper, a handle.
    Rect { x: u32, y: u32, w: u32, h: u32 },
    /// A rectangle with one end rounded into a half circle: the overlay tip
    /// stitched or riveted onto the end of a two tone strap.
    RoundedEnd {
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        end: Side,
    },
    /// A triangle filling its box and pointing to one side: a pointed collar
    /// end, or a decorative chevron.
    Triangle {
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        points: Side,
    },
    /// A circle: rivets, snaps, grommets.
    Circle { cx: u32, cy: u32, r: u32 },
    /// A rectangle with rounded corners of radius `r`: a nameplate, a
    /// strapkeeper loop, a buckle frame (M4e). A radius over half the
    /// shorter side is drawn as half of it (fully rounded ends).
    RoundedRect {
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        r: u32,
    },
    /// A rectangle with its four corners cut off at 45°, `cut` long: the
    /// keepers that hold a Fi tracker, clipped nameplates (M4e). A cut over
    /// half the shorter side is drawn as half of it.
    Clipped {
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        cut: u32,
    },
}

impl Shape {
    /// The same shape moved right by `dx` and down by `dy`.
    pub fn moved(&self, dx: u32, dy: u32) -> Shape {
        let mut shape = self.clone();
        match &mut shape {
            Shape::Rect { x, y, .. }
            | Shape::RoundedEnd { x, y, .. }
            | Shape::Triangle { x, y, .. }
            | Shape::RoundedRect { x, y, .. }
            | Shape::Clipped { x, y, .. } => (*x, *y) = (*x + dx, *y + dy),
            Shape::Circle { cx, cy, .. } => (*cx, *cy) = (*cx + dx, *cy + dy),
        }
        shape
    }

    /// The box the shape occupies: (left, top, right, bottom).
    pub fn bounds(&self) -> (u32, u32, u32, u32) {
        match *self {
            Shape::Rect { x, y, w, h }
            | Shape::RoundedEnd { x, y, w, h, .. }
            | Shape::Triangle { x, y, w, h, .. }
            | Shape::RoundedRect { x, y, w, h, .. }
            | Shape::Clipped { x, y, w, h, .. } => (x, y, x + w, y + h),
            // saturating_sub: a circle poking past the top/left edge would
            // otherwise underflow; `fits_in` still catches it below.
            Shape::Circle { cx, cy, r } => {
                (cx.saturating_sub(r), cy.saturating_sub(r), cx + r, cy + r)
            }
        }
    }

    fn has_zero_size(&self) -> bool {
        match *self {
            Shape::Rect { w, h, .. }
            | Shape::RoundedEnd { w, h, .. }
            | Shape::Triangle { w, h, .. }
            | Shape::RoundedRect { w, h, .. }
            | Shape::Clipped { w, h, .. } => w == 0 || h == 0,
            Shape::Circle { r, .. } => r == 0,
        }
    }

    fn fits_in(&self, width: u32, height: u32) -> bool {
        if let Shape::Circle { cx, cy, r } = *self {
            if r > cx || r > cy {
                return false;
            }
        }
        let (_, _, right, bottom) = self.bounds();
        right <= width && bottom <= height
    }

    /// A rounded end is a half circle as wide as the strap, so the shape must
    /// be at least that half circle long. Shorter than that, it can't be drawn.
    fn rounded_end_too_short(&self) -> bool {
        match *self {
            Shape::RoundedEnd { w, h, end, .. } => match end {
                Side::Top | Side::Bottom => h * 2 < w,
                Side::Left | Side::Right => w * 2 < h,
            },
            _ => false,
        }
    }
}

/// What color a piece is drawn in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fill {
    /// The customer chooses: the piece takes the swatch picked for this zone
    /// (by the zone's name).
    Zone(String),
    /// Always this color: holes, stitching, parts that never change.
    Fixed(Hex),
}

/// One shape in a template, with a label for the maker ("Top rivet").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub label: String,
    pub shape: Shape,
    pub fill: Fill,
    /// Drawn as a ring (only its outline, this thick, in its color) rather
    /// than filled: a D-ring, a buckle frame, an O-ring (M4e). None = filled.
    /// Never `Some(0)`: the editor and the database refuse it.
    pub ring: Option<u32>,
}

impl Piece {
    /// A filled piece.
    pub fn new(label: &str, shape: Shape, fill: Fill) -> Piece {
        Piece {
            label: label.to_string(),
            shape,
            fill,
            ring: None,
        }
    }

    /// The same piece drawn as a ring `thickness` thick.
    pub fn ring(self, thickness: u32) -> Piece {
        Piece {
            ring: Some(thickness),
            ..self
        }
    }
}

/// A part of the product the customer colors, like "Strap" or "Tip", and
/// the palette (by name) its colors come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub name: String,
    pub palette: String,
}

impl Zone {
    pub fn new(name: &str, palette: &str) -> Zone {
        Zone {
            name: name.to_string(),
            palette: palette.to_string(),
        }
    }
}

/// A product shape drawn by the maker. Pieces are drawn in list order, so a
/// later piece sits on top of an earlier one (tip over strap, rivet over tip).
///
/// A template can be *built* from components at a strap width (M4e, see
/// `components.rs`); then the build's shapes are drawn first, and `pieces`
/// are the maker's own extra (custom) shapes on top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub zones: Vec<Zone>,
    pub build: Option<Build>,
    pub pieces: Vec<Piece>,
}

/// Something wrong with a template, worded for the maker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateProblem {
    NoName,
    EmptyCanvas,
    NoZones,
    ZoneWithoutName,
    DuplicateZone(String),
    UnknownPalette {
        zone: String,
        palette: String,
    },
    UnusedZone(String),
    UnknownZone {
        piece: String,
        zone: String,
    },
    ZeroSize(String),
    OutsideCanvas(String),
    TipTooShort(String),
    /// A component reaching past the strap's start or end (M4e).
    OffTheStrap(String),
}

impl fmt::Display for TemplateProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use TemplateProblem::*;
        match self {
            NoName => write!(f, "Give the template a name."),
            EmptyCanvas => write!(f, "The canvas needs a width and a height."),
            NoZones => write!(f, "Add at least one part the customer can color."),
            ZoneWithoutName => write!(f, "Every colorable part needs a name."),
            DuplicateZone(z) => write!(f, "There are two parts called \"{z}\"."),
            UnknownPalette { zone, palette } => write!(
                f,
                "\"{zone}\" takes its colors from \"{palette}\", which doesn't exist."
            ),
            UnusedZone(z) => write!(f, "No shape uses the part \"{z}\"."),
            UnknownZone { piece, zone } => {
                write!(
                    f,
                    "\"{piece}\" uses the part \"{zone}\", which doesn't exist."
                )
            }
            ZeroSize(p) => write!(f, "\"{p}\" has no size."),
            OutsideCanvas(p) => write!(f, "\"{p}\" goes past the edge of the canvas."),
            OffTheStrap(c) => write!(
                f,
                "\"{c}\" goes past the end of the strap; move it along the strap or make the strap longer."
            ),
            TipTooShort(p) => write!(
                f,
                "\"{p}\" is too short for its rounded end (at least half as long as it is wide)."
            ),
        }
    }
}

impl Template {
    pub fn zone(&self, name: &str) -> Option<&Zone> {
        self.zones.iter().find(|z| same_name(&z.name, name))
    }

    /// Everything that's drawn, in order: the build's shapes, then the
    /// custom shapes.
    pub fn drawn_pieces(&self) -> Vec<Piece> {
        let mut pieces = self.build.as_ref().map(Build::pieces).unwrap_or_default();
        pieces.extend(self.pieces.iter().cloned());
        pieces
    }

    /// How many of [`Template::drawn_pieces`] come from the build.
    pub fn built_count(&self) -> usize {
        self.build.as_ref().map_or(0, |b| b.pieces().len())
    }

    /// Every problem at once (not just the first), so a form can show them all.
    /// `palettes` are the ones that exist, to check each zone's palette.
    pub fn problems(&self, palettes: &[Palette]) -> Vec<TemplateProblem> {
        use TemplateProblem::*;
        let mut found = Vec::new();
        if self.name.trim().is_empty() {
            found.push(NoName);
        }
        if self.width == 0 || self.height == 0 {
            found.push(EmptyCanvas);
        }
        if self.zones.is_empty() {
            found.push(NoZones);
        }

        // Zone names: present and unique (ignoring case and spaces, so "Tip"
        // and "tip " count as the same part). Each palette must exist.
        let mut seen: Vec<&str> = Vec::new();
        for zone in &self.zones {
            let name = zone.name.trim();
            if name.is_empty() {
                found.push(ZoneWithoutName);
            } else if seen.iter().any(|s| same_name(s, name)) {
                found.push(DuplicateZone(name.to_string()));
            } else {
                seen.push(name);
            }
            if find_palette(palettes, &zone.palette).is_none() {
                found.push(UnknownPalette {
                    zone: name.to_string(),
                    palette: zone.palette.clone(),
                });
            }
        }

        let drawn = self.drawn_pieces();
        for piece in &drawn {
            if let Fill::Zone(zone) = &piece.fill {
                if self.zone(zone).is_none() {
                    found.push(UnknownZone {
                        piece: piece.label.clone(),
                        zone: zone.clone(),
                    });
                }
            }
            if piece.shape.has_zero_size() {
                found.push(ZeroSize(piece.label.clone()));
            } else if !piece.shape.fits_in(self.width, self.height) {
                found.push(OutsideCanvas(piece.label.clone()));
            }
            if piece.shape.rounded_end_too_short() {
                found.push(TipTooShort(piece.label.clone()));
            }
        }

        if let Some(build) = &self.build {
            for label in build.off_the_strap() {
                found.push(OffTheStrap(label.to_string()));
            }
        }

        // A zone no piece uses would show up in the customer's list but change
        // nothing on the picture: confusing, so flag it.
        for zone in &self.zones {
            let used = drawn
                .iter()
                .any(|p| matches!(&p.fill, Fill::Zone(z) if same_name(z, &zone.name)));
            if !used && !zone.name.trim().is_empty() {
                found.push(UnusedZone(zone.name.trim().to_string()));
            }
        }
        found
    }
}

/// Names compare ignoring case and surrounding spaces.
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

// ---------------------------------------------------------------------------
// Designs
// ---------------------------------------------------------------------------

/// A customer's color choices for one template: zone name → swatch name.
///
/// Stored by name so a design reads like the order note it becomes
/// ("Strap: Juniper, Tip: Lilac"). Saved designs (M7) will need something
/// sturdier, so renaming a color doesn't break them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Design {
    // BTreeMap keeps a stable order, which keeps output and tests predictable.
    choices: BTreeMap<String, String>,
}

impl Design {
    pub fn new() -> Design {
        Design::default()
    }

    /// The customer taps a swatch, then a part: color that zone.
    /// Painting a zone again replaces its color. Refused when the color isn't
    /// in that zone's palette, or is out of stock.
    pub fn paint(
        &mut self,
        template: &Template,
        palettes: &[Palette],
        zone: &str,
        swatch: &str,
    ) -> Result<(), ModelError> {
        let zone = template
            .zone(zone)
            .ok_or_else(|| ModelError::UnknownZone(zone.to_string()))?;
        let palette = find_palette(palettes, &zone.palette)
            .ok_or_else(|| ModelError::UnknownPalette(zone.palette.clone()))?;
        let swatch = palette
            .swatch(swatch)
            .ok_or_else(|| ModelError::NotOffered {
                zone: zone.name.clone(),
                swatch: swatch.to_string(),
            })?;
        if swatch.availability == Availability::OutOfStock {
            return Err(ModelError::OutOfStock(swatch.name.clone()));
        }
        self.choices.insert(zone.name.clone(), swatch.name.clone());
        Ok(())
    }

    /// The swatch chosen for a zone, if any (looked up in the zone's palette).
    pub fn swatch_for<'a>(
        &self,
        template: &Template,
        palettes: &'a [Palette],
        zone: &str,
    ) -> Option<&'a Swatch> {
        let zone = template.zone(zone)?;
        let chosen = self
            .choices
            .iter()
            .find(|(z, _)| same_name(z, &zone.name))
            .map(|(_, s)| s)?;
        find_palette(palettes, &zone.palette)?.swatch(chosen)
    }

    /// Each zone in the template's order with its chosen color (or none yet):
    /// the list shown beside the picture and copied into an order. A chosen
    /// swatch carries its availability, so "limited" can be flagged.
    pub fn summary<'a>(
        &self,
        template: &'a Template,
        palettes: &'a [Palette],
    ) -> Vec<(&'a str, Option<&'a Swatch>)> {
        template
            .zones
            .iter()
            .map(|z| {
                (
                    z.name.as_str(),
                    self.swatch_for(template, palettes, &z.name),
                )
            })
            .collect()
    }

    /// True once every zone has a color.
    pub fn is_complete(&self, template: &Template, palettes: &[Palette]) -> bool {
        self.summary(template, palettes)
            .iter()
            .all(|(_, s)| s.is_some())
    }

    /// Example colors for a preview: zones take their palette's orderable
    /// colors in turn, so two zones sharing a palette get *different* colors
    /// (a two tone preview shouldn't look single color). Wraps around when a
    /// palette runs out; zones whose palette has nothing orderable stay
    /// unpainted.
    pub fn starter(template: &Template, palettes: &[Palette]) -> Design {
        let mut design = Design::new();
        // How many zones have taken a color from each palette so far.
        let mut taken: BTreeMap<String, usize> = BTreeMap::new();
        for zone in &template.zones {
            let Some(palette) = find_palette(palettes, &zone.palette) else {
                continue;
            };
            let orderable: Vec<&Swatch> = palette
                .swatches
                .iter()
                .filter(|s| s.availability != Availability::OutOfStock)
                .collect();
            if orderable.is_empty() {
                continue;
            }
            let turn = taken.entry(palette.name.to_lowercase()).or_default();
            let swatch = orderable[*turn % orderable.len()];
            *turn += 1;
            design
                .choices
                .insert(zone.name.clone(), swatch.name.clone());
        }
        design
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    BadHex(String),
    UnknownZone(String),
    UnknownPalette(String),
    NotOffered { zone: String, swatch: String },
    OutOfStock(String),
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::BadHex(s) => write!(f, "\"{s}\" isn't a color like #1f6f5c."),
            ModelError::UnknownZone(z) => write!(f, "There's no part called \"{z}\"."),
            ModelError::UnknownPalette(p) => write!(f, "There's no palette called \"{p}\"."),
            ModelError::NotOffered { zone, swatch } => {
                write!(f, "\"{swatch}\" isn't one of the colors for {zone}.")
            }
            ModelError::OutOfStock(s) => write!(f, "{s} is out of stock."),
        }
    }
}

impl std::error::Error for ModelError {}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn hex(s: &str) -> Hex {
        Hex::parse(s).unwrap()
    }

    /// A tiny valid two tone strap to break in each test.
    fn strap() -> Template {
        Template {
            name: "Test strap".into(),
            width: 100,
            height: 300,
            zones: vec![Zone::new("Strap", "Biothane"), Zone::new("Tip", "biothane")],
            build: None,
            pieces: vec![
                Piece {
                    label: "Strap".into(),
                    shape: Shape::Rect {
                        x: 40,
                        y: 0,
                        w: 20,
                        h: 300,
                    },
                    fill: Fill::Zone("Strap".into()),
                    ring: None,
                },
                Piece {
                    label: "Tip".into(),
                    shape: Shape::RoundedEnd {
                        x: 40,
                        y: 0,
                        w: 20,
                        h: 60,
                        end: Side::Bottom,
                    },
                    fill: Fill::Zone("tip".into()), // case doesn't matter
                    ring: None,
                },
                Piece {
                    label: "Hole".into(),
                    shape: Shape::Circle {
                        cx: 50,
                        cy: 200,
                        r: 4,
                    },
                    fill: Fill::Fixed(hex("#2b2b2b")),
                    ring: None,
                },
            ],
        }
    }

    fn problems(t: &Template) -> Vec<TemplateProblem> {
        t.problems(&demo::palettes())
    }

    #[test]
    fn hex_is_normalized() {
        assert_eq!(hex("#1F6F5C").as_str(), "#1f6f5c");
        assert_eq!(hex("1f6f5c").as_str(), "#1f6f5c");
        assert_eq!(hex(" #AbC ").as_str(), "#aabbcc");
    }

    #[test]
    fn bad_hex_is_refused() {
        for bad in ["", "#", "#12345", "#1234567", "#ggg000", "red", "#12 456"] {
            assert!(Hex::parse(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn valid_template_has_no_problems() {
        assert_eq!(problems(&strap()), vec![]);
    }

    #[test]
    fn example_templates_are_valid() {
        for t in demo::templates() {
            assert_eq!(problems(&t), vec![], "{} has problems", t.name);
        }
    }

    #[test]
    fn unknown_and_unused_zones_are_reported() {
        let mut t = strap();
        t.pieces[1].fill = Fill::Zone("Keeper".into());
        assert_eq!(
            problems(&t),
            vec![
                TemplateProblem::UnknownZone {
                    piece: "Tip".into(),
                    zone: "Keeper".into()
                },
                TemplateProblem::UnusedZone("Tip".into()),
            ]
        );
    }

    #[test]
    fn zone_palette_must_exist() {
        let mut t = strap();
        t.zones[1].palette = "Leather".into();
        assert_eq!(
            problems(&t),
            vec![TemplateProblem::UnknownPalette {
                zone: "Tip".into(),
                palette: "Leather".into()
            }]
        );
    }

    #[test]
    fn duplicate_zone_names_ignore_case() {
        let mut t = strap();
        t.zones.push(Zone::new(" strap", "Biothane"));
        assert!(problems(&t).contains(&TemplateProblem::DuplicateZone("strap".into())));
    }

    #[test]
    fn shapes_must_fit_and_have_size() {
        let mut t = strap();
        t.pieces[0].shape = Shape::Rect {
            x: 40,
            y: 0,
            w: 20,
            h: 301,
        };
        t.pieces[2].shape = Shape::Circle {
            cx: 3,
            cy: 20,
            r: 4,
        }; // pokes out the left
        t.pieces.push(Piece {
            label: "Nothing".into(),
            shape: Shape::Rect {
                x: 0,
                y: 0,
                w: 0,
                h: 10,
            },
            fill: Fill::Zone("Strap".into()),
            ring: None,
        });
        assert_eq!(
            problems(&t),
            vec![
                TemplateProblem::OutsideCanvas("Strap".into()),
                TemplateProblem::OutsideCanvas("Hole".into()),
                TemplateProblem::ZeroSize("Nothing".into()),
            ]
        );
    }

    #[test]
    fn rounded_tip_needs_room_for_its_half_circle() {
        let mut t = strap();
        // 20 wide → the half circle is 10 long, so 10 is fine and 9 isn't.
        t.pieces[1].shape = Shape::RoundedEnd {
            x: 40,
            y: 0,
            w: 20,
            h: 10,
            end: Side::Bottom,
        };
        assert_eq!(problems(&t), vec![]);
        t.pieces[1].shape = Shape::RoundedEnd {
            x: 40,
            y: 0,
            w: 20,
            h: 9,
            end: Side::Bottom,
        };
        assert_eq!(
            problems(&t),
            vec![TemplateProblem::TipTooShort("Tip".into())]
        );
    }

    #[test]
    fn empty_template_lists_every_problem() {
        let t = Template {
            name: " ".into(),
            width: 0,
            height: 10,
            zones: vec![],
            build: None,
            pieces: vec![],
        };
        assert_eq!(
            problems(&t),
            vec![
                TemplateProblem::NoName,
                TemplateProblem::EmptyCanvas,
                TemplateProblem::NoZones
            ]
        );
    }

    #[test]
    fn painting_fills_zones_in_template_order() {
        let t = strap();
        let palettes = demo::palettes();
        let mut d = Design::new();
        assert!(!d.is_complete(&t, &palettes));

        d.paint(&t, &palettes, "tip", "lilac").unwrap();
        d.paint(&t, &palettes, "Strap", "Juniper").unwrap();
        let names: Vec<_> = d
            .summary(&t, &palettes)
            .into_iter()
            .map(|(zone, s)| (zone, s.map(|s| s.name.as_str())))
            .collect();
        // Template order (Strap, Tip), names as the template and palette spell them.
        assert_eq!(
            names,
            vec![("Strap", Some("Juniper")), ("Tip", Some("Lilac"))]
        );
        assert!(d.is_complete(&t, &palettes));
    }

    #[test]
    fn painting_again_replaces_the_color() {
        let t = strap();
        let palettes = demo::palettes();
        let mut d = Design::new();
        d.paint(&t, &palettes, "Tip", "Lilac").unwrap();
        d.paint(&t, &palettes, "TIP", "Marigold").unwrap();
        assert_eq!(d.swatch_for(&t, &palettes, "Tip").unwrap().name, "Marigold");
    }

    #[test]
    fn a_zone_only_offers_its_own_palette() {
        let t = &demo::templates()[1]; // two tone leash: Strap, Tip, Hardware
        let palettes = demo::palettes();
        let mut d = Design::new();
        d.paint(t, &palettes, "Hardware", "Brass").unwrap();
        assert_eq!(
            d.paint(t, &palettes, "Strap", "Brass"),
            Err(ModelError::NotOffered {
                zone: "Strap".into(),
                swatch: "Brass".into()
            })
        );
        assert_eq!(
            d.paint(t, &palettes, "Hardware", "Lilac"),
            Err(ModelError::NotOffered {
                zone: "Hardware".into(),
                swatch: "Lilac".into()
            })
        );
    }

    #[test]
    fn out_of_stock_is_refused_and_limited_is_flagged() {
        let t = strap();
        let palettes = demo::palettes();
        let mut d = Design::new();
        assert_eq!(
            d.paint(&t, &palettes, "Strap", "Rose"),
            Err(ModelError::OutOfStock("Rose".into()))
        );
        d.paint(&t, &palettes, "Strap", "Berry").unwrap();
        let (_, chosen) = d.summary(&t, &palettes)[0];
        assert_eq!(chosen.unwrap().availability, Availability::Limited);
    }

    #[test]
    fn starter_design_gives_each_zone_the_next_orderable_color() {
        let t = &demo::templates()[1];
        let mut palettes = demo::palettes();
        // Cherry sold out (skipped), Tangerine limited (still fine to show).
        palettes[0].swatches[0].availability = Availability::OutOfStock;
        palettes[0].swatches[1].availability = Availability::Limited;
        palettes[1].swatches.clear(); // no hardware finishes at all

        let d = Design::starter(t, &palettes);
        let names: Vec<_> = d
            .summary(t, &palettes)
            .into_iter()
            .map(|(zone, s)| (zone, s.map(|s| s.name.as_str())))
            .collect();
        assert_eq!(
            names,
            vec![
                ("Strap", Some("Tangerine")),
                ("Tip", Some("Marigold")),
                ("Hardware", None)
            ]
        );
    }

    #[test]
    fn starter_design_wraps_around_a_short_palette() {
        let t = &demo::templates()[2]; // collar: Strap, Tip, Keeper from Biothane
        let mut palettes = demo::palettes();
        palettes[0].swatches.truncate(2); // only Cherry and Tangerine
        let d = Design::starter(t, &palettes);
        let keeper = d.swatch_for(t, &palettes, "Keeper").unwrap();
        assert_eq!(keeper.name, "Cherry");
    }

    #[test]
    fn painting_unknown_things_is_refused() {
        let t = strap();
        let palettes = demo::palettes();
        let mut d = Design::new();
        assert_eq!(
            d.paint(&t, &palettes, "Handle", "Lilac"),
            Err(ModelError::UnknownZone("Handle".into()))
        );
        assert_eq!(
            d.paint(&t, &palettes, "Tip", "Plaid"),
            Err(ModelError::NotOffered {
                zone: "Tip".into(),
                swatch: "Plaid".into()
            })
        );
        assert_eq!(d, Design::new(), "a refused paint changes nothing");
    }
}
