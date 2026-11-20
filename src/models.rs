//! Domain models.
//!
//! Three ideas carry the whole app:
//! - A **template** is what the maker draws once: a canvas plus a list of
//!   *pieces* (simple shapes: rectangles, rounded tips, triangles, circles).
//! - A **zone** is a part of the product the customer gets to color, like
//!   "Strap" or "Tip". Several pieces can share one zone (a collar's strap and
//!   its pointed end are one zone), and some pieces have a *fixed* color
//!   instead (rivets, hardware), so the customer can't paint them.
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

/// A color the maker sells: a name customers will see and its shade.
///
/// A photo of the real material (for its texture) is planned for M3; until
/// then a swatch is drawn as a flat color.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swatch {
    pub name: String,
    pub hex: Hex,
}

impl Swatch {
    pub fn new(name: &str, hex: &str) -> Result<Swatch, ModelError> {
        Ok(Swatch {
            name: name.trim().to_string(),
            hex: Hex::parse(hex)?,
        })
    }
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
}

impl Shape {
    /// The box the shape occupies: (left, top, right, bottom).
    pub fn bounds(&self) -> (u32, u32, u32, u32) {
        match *self {
            Shape::Rect { x, y, w, h }
            | Shape::RoundedEnd { x, y, w, h, .. }
            | Shape::Triangle { x, y, w, h, .. } => (x, y, x + w, y + h),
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
            | Shape::Triangle { w, h, .. } => w == 0 || h == 0,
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
    /// Always this color: rivets, hardware, stitching.
    Fixed(Hex),
}

/// One shape in a template, with a label for the maker ("Top rivet").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub label: String,
    pub shape: Shape,
    pub fill: Fill,
}

/// A part of the product the customer colors, like "Strap" or "Tip".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub name: String,
}

/// A product shape drawn by the maker. Pieces are drawn in list order, so a
/// later piece sits on top of an earlier one (tip over strap, rivet over tip).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub zones: Vec<Zone>,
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
    UnusedZone(String),
    UnknownZone { piece: String, zone: String },
    ZeroSize(String),
    OutsideCanvas(String),
    TipTooShort(String),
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
            UnusedZone(z) => write!(f, "No shape uses the part \"{z}\"."),
            UnknownZone { piece, zone } => {
                write!(f, "\"{piece}\" uses the part \"{zone}\", which doesn't exist.")
            }
            ZeroSize(p) => write!(f, "\"{p}\" has no size."),
            OutsideCanvas(p) => write!(f, "\"{p}\" goes past the edge of the canvas."),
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

    /// Every problem at once (not just the first), so a form can show them all.
    pub fn problems(&self) -> Vec<TemplateProblem> {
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
        // and "tip " count as the same part).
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
        }

        for piece in &self.pieces {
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

        // A zone no piece uses would show up in the customer's list but change
        // nothing on the picture: confusing, so flag it.
        for zone in &self.zones {
            let used = self
                .pieces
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
fn same_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

// ---------------------------------------------------------------------------
// Designs
// ---------------------------------------------------------------------------

/// A customer's color choices for one template: zone name → swatch name.
///
/// Stored by name so a design reads like the order note it becomes
/// ("Strap: Juniper, Tip: Lilac"). When designs are saved (M2) they'll point
/// at database ids instead, so renaming a color doesn't break them.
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
    /// Painting a zone again replaces its color.
    pub fn paint(
        &mut self,
        template: &Template,
        palette: &[Swatch],
        zone: &str,
        swatch: &str,
    ) -> Result<(), ModelError> {
        let zone = template
            .zone(zone)
            .ok_or_else(|| ModelError::UnknownZone(zone.to_string()))?;
        let swatch = find_swatch(palette, swatch)
            .ok_or_else(|| ModelError::UnknownSwatch(swatch.to_string()))?;
        self.choices
            .insert(zone.name.clone(), swatch.name.clone());
        Ok(())
    }

    /// The swatch chosen for a zone, if any.
    pub fn swatch_for<'a>(&self, zone: &str, palette: &'a [Swatch]) -> Option<&'a Swatch> {
        let chosen = self
            .choices
            .iter()
            .find(|(z, _)| same_name(z, zone))
            .map(|(_, s)| s)?;
        find_swatch(palette, chosen)
    }

    /// Each zone in the template's order with its chosen color (or none yet):
    /// the list shown beside the picture and copied into an order.
    pub fn summary<'a>(
        &self,
        template: &'a Template,
        palette: &'a [Swatch],
    ) -> Vec<(&'a str, Option<&'a Swatch>)> {
        template
            .zones
            .iter()
            .map(|z| (z.name.as_str(), self.swatch_for(&z.name, palette)))
            .collect()
    }

    /// True once every zone has a color.
    pub fn is_complete(&self, template: &Template, palette: &[Swatch]) -> bool {
        self.summary(template, palette).iter().all(|(_, s)| s.is_some())
    }
}

fn find_swatch<'a>(palette: &'a [Swatch], name: &str) -> Option<&'a Swatch> {
    palette.iter().find(|s| same_name(&s.name, name))
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    BadHex(String),
    UnknownZone(String),
    UnknownSwatch(String),
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::BadHex(s) => write!(f, "\"{s}\" isn't a color like #1f6f5c."),
            ModelError::UnknownZone(z) => write!(f, "There's no part called \"{z}\"."),
            ModelError::UnknownSwatch(s) => write!(f, "There's no color called \"{s}\"."),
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
            zones: vec![Zone { name: "Strap".into() }, Zone { name: "Tip".into() }],
            pieces: vec![
                Piece {
                    label: "Strap".into(),
                    shape: Shape::Rect { x: 40, y: 0, w: 20, h: 300 },
                    fill: Fill::Zone("Strap".into()),
                },
                Piece {
                    label: "Tip".into(),
                    shape: Shape::RoundedEnd { x: 40, y: 0, w: 20, h: 60, end: Side::Bottom },
                    fill: Fill::Zone("tip".into()), // case doesn't matter
                },
                Piece {
                    label: "Rivet".into(),
                    shape: Shape::Circle { cx: 50, cy: 20, r: 4 },
                    fill: Fill::Fixed(hex("#b8a06a")),
                },
            ],
        }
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
        assert_eq!(strap().problems(), vec![]);
    }

    #[test]
    fn example_templates_are_valid() {
        for t in demo::templates() {
            assert_eq!(t.problems(), vec![], "{} has problems", t.name);
        }
    }

    #[test]
    fn unknown_and_unused_zones_are_reported() {
        let mut t = strap();
        t.pieces[1].fill = Fill::Zone("Keeper".into());
        assert_eq!(
            t.problems(),
            vec![
                TemplateProblem::UnknownZone { piece: "Tip".into(), zone: "Keeper".into() },
                TemplateProblem::UnusedZone("Tip".into()),
            ]
        );
    }

    #[test]
    fn duplicate_zone_names_ignore_case() {
        let mut t = strap();
        t.zones.push(Zone { name: " strap".into() });
        assert!(t.problems().contains(&TemplateProblem::DuplicateZone("strap".into())));
    }

    #[test]
    fn shapes_must_fit_and_have_size() {
        let mut t = strap();
        t.pieces[0].shape = Shape::Rect { x: 40, y: 0, w: 20, h: 301 };
        t.pieces[2].shape = Shape::Circle { cx: 3, cy: 20, r: 4 }; // pokes out the left
        t.pieces.push(Piece {
            label: "Nothing".into(),
            shape: Shape::Rect { x: 0, y: 0, w: 0, h: 10 },
            fill: Fill::Zone("Strap".into()),
        });
        assert_eq!(
            t.problems(),
            vec![
                TemplateProblem::OutsideCanvas("Strap".into()),
                TemplateProblem::OutsideCanvas("Rivet".into()),
                TemplateProblem::ZeroSize("Nothing".into()),
            ]
        );
    }

    #[test]
    fn rounded_tip_needs_room_for_its_half_circle() {
        let mut t = strap();
        // 20 wide → the half circle is 10 long, so 10 is fine and 9 isn't.
        t.pieces[1].shape = Shape::RoundedEnd { x: 40, y: 0, w: 20, h: 10, end: Side::Bottom };
        assert_eq!(t.problems(), vec![]);
        t.pieces[1].shape = Shape::RoundedEnd { x: 40, y: 0, w: 20, h: 9, end: Side::Bottom };
        assert_eq!(t.problems(), vec![TemplateProblem::TipTooShort("Tip".into())]);
    }

    #[test]
    fn empty_template_lists_every_problem() {
        let t = Template { name: " ".into(), width: 0, height: 10, zones: vec![], pieces: vec![] };
        assert_eq!(
            t.problems(),
            vec![TemplateProblem::NoName, TemplateProblem::EmptyCanvas, TemplateProblem::NoZones]
        );
    }

    #[test]
    fn painting_fills_zones_in_template_order() {
        let t = strap();
        let palette = demo::palette();
        let mut d = Design::new();
        assert!(!d.is_complete(&t, &palette));

        d.paint(&t, &palette, "tip", "lilac").unwrap();
        d.paint(&t, &palette, "Strap", "Juniper").unwrap();
        let names: Vec<_> = d
            .summary(&t, &palette)
            .into_iter()
            .map(|(zone, s)| (zone, s.map(|s| s.name.as_str())))
            .collect();
        // Template order (Strap, Tip), names as the template and palette spell them.
        assert_eq!(names, vec![("Strap", Some("Juniper")), ("Tip", Some("Lilac"))]);
        assert!(d.is_complete(&t, &palette));
    }

    #[test]
    fn painting_again_replaces_the_color() {
        let t = strap();
        let palette = demo::palette();
        let mut d = Design::new();
        d.paint(&t, &palette, "Tip", "Lilac").unwrap();
        d.paint(&t, &palette, "TIP", "Marigold").unwrap();
        assert_eq!(d.swatch_for("Tip", &palette).unwrap().name, "Marigold");
    }

    #[test]
    fn painting_unknown_things_is_refused() {
        let t = strap();
        let palette = demo::palette();
        let mut d = Design::new();
        assert_eq!(
            d.paint(&t, &palette, "Handle", "Lilac"),
            Err(ModelError::UnknownZone("Handle".into()))
        );
        assert_eq!(
            d.paint(&t, &palette, "Tip", "Plaid"),
            Err(ModelError::UnknownSwatch("Plaid".into()))
        );
        assert_eq!(d, Design::new(), "a refused paint changes nothing");
    }
}
