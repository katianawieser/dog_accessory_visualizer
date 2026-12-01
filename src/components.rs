//! Components (M4e-2): the building blocks of a leash or collar, sized from
//! the strap's width. Pure: values in, pieces out.
//!
//! Makers think in parts of a product ("a collar strap, a buckle, a keeper,
//! a Fi mount"), and biothane comes in a few standard widths. So instead of
//! drawing every shape by hand, a template can be *built*: a [`Build`] is a
//! strap width, a direction, and a list of components, each placed **at a
//! distance along the strap**. Each component draws its own shapes from the
//! width: change 5/8" to 1" and the buckle, keepers, rivets and Fi mount
//! all redraw to fit. Positions along the strap (not x/y) mean components
//! can only slide along it, which is the "snap onto the strap" the editor
//! (M4f) will use when dragging.
//!
//! Units are millimetres for widths and sizes. Lengths are drawing lengths:
//! a real 1.8 m leash would be a hair-thin line at its real width, so the
//! drawing shortens it.
//!
//! Parts still only mean color: each component says which parts color it
//! (a keeper colors "Keeper", a buckle colors "Hardware").

use crate::models::{Fill, Hex, Piece, Shape, Side, Template, Zone};

// ---------------------------------------------------------------------------
// Widths, directions, choices
// ---------------------------------------------------------------------------

/// The standard biothane widths (as sold by makers in the Fi maker market).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrapWidth {
    W3_8,
    W1_2,
    W5_8,
    W3_4,
    W1,
    W1_1_2,
}

impl StrapWidth {
    pub const ALL: [StrapWidth; 6] = [
        StrapWidth::W3_8,
        StrapWidth::W1_2,
        StrapWidth::W5_8,
        StrapWidth::W3_4,
        StrapWidth::W1,
        StrapWidth::W1_1_2,
    ];

    /// Millimetres, rounded (template units are millimetres).
    pub fn mm(self) -> u32 {
        match self {
            StrapWidth::W3_8 => 10,
            StrapWidth::W1_2 => 13,
            StrapWidth::W5_8 => 16,
            StrapWidth::W3_4 => 19,
            StrapWidth::W1 => 25,
            StrapWidth::W1_1_2 => 38,
        }
    }

    /// The value a form (and later the database) uses: "5/8".
    pub fn key(self) -> &'static str {
        match self {
            StrapWidth::W3_8 => "3/8",
            StrapWidth::W1_2 => "1/2",
            StrapWidth::W5_8 => "5/8",
            StrapWidth::W3_4 => "3/4",
            StrapWidth::W1 => "1",
            StrapWidth::W1_1_2 => "1-1/2",
        }
    }

    pub fn from_key(key: &str) -> Option<StrapWidth> {
        StrapWidth::ALL.into_iter().find(|w| w.key() == key.trim())
    }

    /// What the maker reads: inches first (how biothane is sold), then mm.
    pub fn label(self) -> String {
        format!("{}\" ({} mm)", self.key(), self.mm())
    }
}

/// Which way the strap runs on the canvas: a collar lies across, a leash
/// hangs down. The strap starts at the left or the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// How the end of a strap (its tail) is cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrapEnd {
    Square,
    Rounded,
    Pointed,
}

/// Which half of a quick-release buckle: the one at the start of the strap,
/// or the one at its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    Start,
    End,
}

/// Where a strap is cut in two, and the part that colors the second piece
/// (Strap B on a Fi collar, where the tracker joins the two).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split {
    pub at: u32,
    pub part: String,
}

/// One building block. Strap-like parts (biothane) are named by a `String`;
/// hardware takes a [`Fill`], so it can be a part (a finish the customer
/// picks) or a fixed color (a black plastic buckle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Component {
    /// The strap itself, `length` long, starting here, maybe cut in two.
    Strap {
        length: u32,
        end: StrapEnd,
        part: String,
        split: Option<Split>,
    },
    /// A classic buckle: a frame and tongue just before the strap's start.
    ClassicBuckle {
        hardware: Fill,
    },
    /// One half of a side-release (quick-release) buckle.
    QuickRelease {
        half: Half,
        hardware: Fill,
    },
    /// A D-ring, with the two rivets that close the fold before it.
    DRing {
        hardware: Fill,
    },
    /// A loop around the strap: a strapkeeper, a keeper.
    Keeper {
        part: String,
    },
    /// A plate riveted on the strap (engraving text comes later).
    Nameplate {
        part: String,
        hardware: Fill,
    },
    /// A two-tone overlay over the strap with a rounded end and two rivets,
    /// `length` long.
    TipOverlay {
        length: u32,
        part: String,
        hardware: Fill,
    },
    /// A Fi tracker, centred here: the module (fixed black), its two
    /// brackets, and a keeper on each side holding it (two rivets each).
    FiMount {
        keeper_a: String,
        keeper_b: String,
        hardware: Fill,
    },
    Rivet {
        hardware: Fill,
    },
    /// Adjustment holes, `count` of them.
    HoleRow {
        count: u32,
    },
    /// A leash's snap clip, swivel and ring, just before the strap's start.
    Clip {
        hardware: Fill,
    },
    /// A leash handle: the strap folded into a loop, starting here.
    Handle {
        part: String,
    },
    /// One of the maker's own component designs (M4g), with the template
    /// part that fills each of its color slots: (slot, part).
    Custom {
        design: CustomDesign,
        slots: Vec<(String, String)>,
    },
}

/// A maker's own component design (M4g, see `designs.rs`), as placed on a
/// template: its name (how templates refer to it, like palettes), the strap
/// width it's drawn at, and its drawing (a small template whose parts are
/// the color slots, drawn around the canvas centre). Embedded so a build
/// stays pure and can draw itself; loaded fresh from the design each time,
/// so editing a design changes every template that uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomDesign {
    pub name: String,
    pub drawn_at: StrapWidth,
    pub drawing: Box<Template>,
}

impl CustomDesign {
    /// The design's color slots, in order.
    pub fn slots(&self) -> impl Iterator<Item = &Zone> {
        self.drawing.zones.iter()
    }
}

impl Component {
    /// What the maker reads: "Fi mount".
    pub fn kind_label(&self) -> &'static str {
        match self {
            Component::Strap { split: Some(_), .. } => "Strap (two pieces)",
            Component::Strap { .. } => "Strap",
            Component::ClassicBuckle { .. } => "Classic buckle",
            Component::QuickRelease {
                half: Half::Start, ..
            } => "Quick release (start)",
            Component::QuickRelease {
                half: Half::End, ..
            } => "Quick release (end)",
            Component::DRing { .. } => "D-ring",
            Component::Keeper { .. } => "Keeper",
            Component::Nameplate { .. } => "Nameplate",
            Component::TipOverlay { .. } => "Tip overlay",
            Component::FiMount { .. } => "Fi mount",
            Component::Rivet { .. } => "Rivet",
            Component::HoleRow { .. } => "Holes",
            Component::Clip { .. } => "Clip",
            Component::Handle { .. } => "Handle",
            Component::Custom { .. } => "Your component",
        }
    }

    /// Every part this component colors, with what it's made of. Fixed
    /// colors aren't parts.
    pub fn parts(&self) -> Vec<(&str, Material)> {
        fn metal(fill: &Fill) -> Vec<(&str, Material)> {
            match fill {
                Fill::Zone(name) => vec![(name.as_str(), Material::Hardware)],
                Fill::Fixed(_) => vec![],
            }
        }
        fn strap(name: &str) -> (&str, Material) {
            (name, Material::Strap)
        }
        match self {
            Component::Strap { part, split, .. } => {
                let mut parts = vec![strap(part)];
                parts.extend(split.iter().map(|s| strap(&s.part)));
                parts
            }
            Component::ClassicBuckle { hardware }
            | Component::QuickRelease { hardware, .. }
            | Component::DRing { hardware }
            | Component::Rivet { hardware }
            | Component::Clip { hardware } => metal(hardware),
            Component::Keeper { part } | Component::Handle { part } => vec![strap(part)],
            Component::Nameplate { part, hardware }
            | Component::TipOverlay { part, hardware, .. } => {
                let mut parts = vec![strap(part)];
                parts.extend(metal(hardware));
                parts
            }
            Component::FiMount {
                keeper_a,
                keeper_b,
                hardware,
            } => {
                let mut parts = vec![strap(keeper_a), strap(keeper_b)];
                parts.extend(metal(hardware));
                parts
            }
            Component::HoleRow { .. } => vec![],
            Component::Custom { slots, .. } => slots.iter().map(|(_, part)| strap(part)).collect(),
        }
    }

    /// Every part name in this component, to change (a part renamed).
    pub fn part_names_mut(&mut self) -> Vec<&mut String> {
        fn metal(fill: &mut Fill) -> Vec<&mut String> {
            match fill {
                Fill::Zone(name) => vec![name],
                Fill::Fixed(_) => vec![],
            }
        }
        match self {
            Component::Strap { part, split, .. } => {
                let mut names = vec![part];
                names.extend(split.iter_mut().map(|s| &mut s.part));
                names
            }
            Component::ClassicBuckle { hardware }
            | Component::QuickRelease { hardware, .. }
            | Component::DRing { hardware }
            | Component::Rivet { hardware }
            | Component::Clip { hardware } => metal(hardware),
            Component::Keeper { part } | Component::Handle { part } => vec![part],
            Component::Nameplate { part, hardware }
            | Component::TipOverlay { part, hardware, .. } => {
                let mut names = vec![part];
                names.extend(metal(hardware));
                names
            }
            Component::FiMount {
                keeper_a,
                keeper_b,
                hardware,
            } => {
                let mut names = vec![keeper_a, keeper_b];
                names.extend(metal(hardware));
                names
            }
            Component::HoleRow { .. } => vec![],
            Component::Custom { slots, .. } => slots.iter_mut().map(|(_, part)| part).collect(),
        }
    }
}

/// A component in a build, with the maker's name for it ("Strapkeeper")
/// and its place along the strap (from the strap's start).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub label: String,
    pub at: u32,
    pub component: Component,
}

impl Placed {
    pub fn new(label: &str, at: u32, component: Component) -> Placed {
        Placed {
            label: label.to_string(),
            at,
            component,
        }
    }
}

/// What a part is made of, which decides the palette it offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    Strap,
    Hardware,
}

/// A template made of components: a width, a direction, where the strap
/// starts on the canvas, and the components, drawn in list order (later
/// ones on top).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    pub width: StrapWidth,
    pub axis: Axis,
    /// The canvas point where the strap starts, on its middle line. Fixed,
    /// so changing the width doesn't move anything else on the canvas.
    pub origin: (u32, u32),
    pub components: Vec<Placed>,
}

/// Space left around the drawing, in template units.
pub const MARGIN: u32 = 12;

/// The Fi tracker module's size (it doesn't change with the strap).
const FI_LENGTH: f64 = 36.0;
const FI_ACROSS: f64 = 28.0;
/// The Fi module and its brackets: always dark.
const FI_BLACK: &str = "#1c1c1e";
const FI_BRACKET: &str = "#3a3a3e";
/// Adjustment holes and the leash swivel.
const HOLE: &str = "#2b2b2b";
const SWIVEL: &str = "#6f747c";

impl Build {
    /// A build with its strap starting at the canvas's top-left corner;
    /// [`Build::fit`] then moves it so everything is on the canvas.
    pub fn new(width: StrapWidth, axis: Axis, components: Vec<Placed>) -> Build {
        Build {
            width,
            axis,
            origin: (0, 0),
            components,
        }
    }

    /// Every component's shapes in strap coordinates (not yet placed), and
    /// which component each came from.
    fn raw(&self) -> Vec<(usize, RawPiece)> {
        let mut pen = Pen {
            axis: self.axis,
            w: f64::from(self.width.mm()),
            out: Vec::new(),
        };
        let mut out = Vec::new();
        for (index, placed) in self.components.iter().enumerate() {
            pen.component(placed);
            out.extend(pen.out.drain(..).map(|raw| (index, raw)));
        }
        out
    }

    /// The shapes on the canvas, each with the index of its component.
    pub fn pieces_by_component(&self) -> Vec<(usize, Piece)> {
        let (dx, dy) = (f64::from(self.origin.0), f64::from(self.origin.1));
        self.raw()
            .into_iter()
            .map(|(index, raw)| (index, raw.to_piece(dx, dy)))
            .collect()
    }

    /// The shapes on the canvas.
    pub fn pieces(&self) -> Vec<Piece> {
        self.pieces_by_component()
            .into_iter()
            .map(|(_, p)| p)
            .collect()
    }

    /// The canvas area the drawing covers, from the origin: (left, top,
    /// right, bottom) in fractional units; None when there's nothing.
    fn extent(&self) -> Option<(f64, f64, f64, f64)> {
        let raw = self.raw();
        if raw.is_empty() {
            return None;
        }
        let (mut left, mut top, mut right, mut bottom) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (_, piece) in &raw {
            let (l, t, r, b) = piece.bounds();
            (left, top, right, bottom) = (left.min(l), top.min(t), right.max(r), bottom.max(b));
        }
        let (ox, oy) = (f64::from(self.origin.0), f64::from(self.origin.1));
        Some((left + ox, top + oy, right + ox, bottom + oy))
    }

    /// Move the strap's start so the drawing begins `MARGIN` from the
    /// top-left; returns the canvas size that fits it.
    pub fn fit(&mut self) -> (u32, u32) {
        self.origin = (0, 0);
        let Some((left, top, right, bottom)) = self.extent() else {
            return (2 * MARGIN, 2 * MARGIN);
        };
        let margin = f64::from(MARGIN);
        let (dx, dy) = ((margin - left).round(), (margin - top).round());
        self.origin = (dx.max(0.0) as u32, dy.max(0.0) as u32);
        (
            (right + dx + margin).ceil() as u32,
            (bottom + dy + margin).ceil() as u32,
        )
    }

    /// The components that hang off the strap: a keeper, nameplate, Fi
    /// mount, rivet, hole row, D-ring or tip reaching past the strap's start
    /// or end (as can happen after a width change). Buckles, clips, quick
    /// releases and handles sit beyond the ends by design, so they're fine.
    pub fn off_the_strap(&self) -> Vec<&str> {
        self.overhangs()
            .into_iter()
            .map(|(index, ..)| self.components[index].label.as_str())
            .collect()
    }

    /// Slide each component that hangs off the strap back onto it, just far
    /// enough (after a width change, a row of holes spaced for a wider strap
    /// can run past the tail). One that's longer than the strap stays put,
    /// and [`Build::off_the_strap`] keeps listing it.
    pub fn keep_on_strap(&mut self) {
        for (index, before, after) in self.overhangs() {
            let placed = &mut self.components[index];
            if before > 0.0 && after > 0.0 {
                continue; // longer than the strap: nowhere to slide to
            }
            let at = f64::from(placed.at) + before - after;
            placed.at = at.round().max(0.0) as u32;
        }
    }

    /// For each component that must sit on the strap but doesn't: its index
    /// and how far it reaches before the strap's start and past its end.
    fn overhangs(&self) -> Vec<(usize, f64, f64)> {
        // Things sit on the strap's straight part: not on a pointed tip
        // or a rounded end (five holes at 1" used to end on the point).
        let w = f64::from(self.width.mm());
        let length = self.components.iter().find_map(|p| match p.component {
            Component::Strap { length, end, .. } => {
                let length = f64::from(length);
                let tip = match end {
                    StrapEnd::Square => 0.0,
                    StrapEnd::Rounded => w / 2.0,
                    StrapEnd::Pointed => (w * 0.9).min(length),
                };
                Some(length - tip)
            }
            _ => None,
        });
        let Some(length) = length else {
            return Vec::new();
        };
        let raw = self.raw();
        let mut out = Vec::new();
        for (index, placed) in self.components.iter().enumerate() {
            let on_the_strap = matches!(
                placed.component,
                Component::Keeper { .. }
                    | Component::Nameplate { .. }
                    | Component::FiMount { .. }
                    | Component::Rivet { .. }
                    | Component::HoleRow { .. }
                    | Component::DRing { .. }
                    | Component::TipOverlay { .. }
            );
            if !on_the_strap {
                continue;
            }
            let (mut from, mut to) = (f64::MAX, f64::MIN);
            for (_, piece) in raw.iter().filter(|(i, _)| *i == index) {
                let (l, t, r, b) = piece.bounds();
                let (a, z) = match self.axis {
                    Axis::Horizontal => (l, r),
                    Axis::Vertical => (t, b),
                };
                (from, to) = (from.min(a), to.max(z));
            }
            // Half a unit of slack, for rounding.
            let before = (-from - 0.5).max(0.0).ceil();
            let after = (to - length - 0.5).max(0.0).ceil();
            if before > 0.0 || after > 0.0 {
                out.push((index, before, after));
            }
        }
        out
    }

    /// Where a dragged component can snap to, as (component index, place
    /// along the strap): the strap's start, split and end, and where every
    /// other component sits. The editor (M4f-2) leaves out the dragged
    /// component's own points.
    pub fn snap_points(&self) -> Vec<(usize, u32)> {
        let mut points = Vec::new();
        for (index, placed) in self.components.iter().enumerate() {
            points.push((index, placed.at));
            if let Component::Strap { length, split, .. } = &placed.component {
                if let Some(split) = split {
                    points.push((index, placed.at + split.at));
                }
                points.push((index, placed.at + length));
            }
        }
        points
    }

    /// The parts the components color, in order of first use (names
    /// compared ignoring case), with what they're made of.
    pub fn parts(&self) -> Vec<(String, Material)> {
        let mut parts: Vec<(String, Material)> = Vec::new();
        for placed in &self.components {
            for (name, material) in placed.component.parts() {
                if !parts.iter().any(|(n, _)| crate::models::same_name(n, name)) {
                    parts.push((name.to_string(), material));
                }
            }
        }
        parts
    }

    /// The components that color part `zone`, by label.
    pub fn using(&self, zone: &str) -> Vec<&str> {
        self.components
            .iter()
            .filter(|p| {
                p.component
                    .parts()
                    .iter()
                    .any(|(name, _)| crate::models::same_name(name, zone))
            })
            .map(|p| p.label.as_str())
            .collect()
    }

    /// A template drawn from this build (fitted to its canvas): strap parts
    /// offer `strap_palette`, hardware parts `hardware_palette`.
    pub fn template(mut self, name: &str, strap_palette: &str, hardware_palette: &str) -> Template {
        self.keep_on_strap();
        let (width, height) = self.fit();
        let zones = self
            .parts()
            .into_iter()
            .map(|(part, material)| {
                let palette = match material {
                    Material::Strap => strap_palette,
                    Material::Hardware => hardware_palette,
                };
                Zone::new(&part, palette)
            })
            .collect();
        Template {
            name: name.trim().to_string(),
            width,
            height,
            zones,
            build: Some(self),
            pieces: Vec::new(),
        }
    }
}

/// The template with its build at a new strap width. Components that would
/// hang off the strap slide back onto it; nothing else moves: the strap
/// keeps its start, so custom shapes still line up. If the wider
/// drawing would poke past the top or left edge, everything (build and
/// custom shapes) shifts by the same amount; the canvas grows to fit, and
/// when there are no custom shapes it's fitted exactly (so it shrinks too).
pub fn change_width(template: &Template, width: StrapWidth) -> Template {
    let mut changed = template.clone();
    let Some(build) = changed.build.as_mut() else {
        return changed;
    };
    build.width = width;
    build.keep_on_strap();
    if changed.pieces.is_empty() {
        let (w, h) = build.fit();
        (changed.width, changed.height) = (w, h);
        return changed;
    }
    let Some((left, top, right, bottom)) = build.extent() else {
        return changed;
    };
    let margin = f64::from(MARGIN);
    let dx = (margin - left).max(0.0).ceil() as u32;
    let dy = (margin - top).max(0.0).ceil() as u32;
    build.origin = (build.origin.0 + dx, build.origin.1 + dy);
    for piece in &mut changed.pieces {
        piece.shape = piece.shape.moved(dx, dy);
    }
    changed.width = changed
        .width
        .max((right + f64::from(dx) + margin).ceil() as u32);
    changed.height = changed
        .height
        .max((bottom + f64::from(dy) + margin).ceil() as u32);
    changed
}

/// A strap length the "Start with a strap" form offers, per direction: as
/// long as the ready-made collars and leashes.
pub fn default_strap_length(axis: Axis) -> u32 {
    match axis {
        Axis::Horizontal => 360,
        Axis::Vertical => 420,
    }
}

/// Give a template without components (a blank canvas, or one drawn by hand)
/// a strap to build on, so the tray can add the rest. The strap is colored
/// by `part`, which is added (offering `palette`) if the template doesn't
/// have it. It starts far enough in from the top-left for a buckle or a
/// clip to fit before it, and the canvas grows if the strap needs more room;
/// the maker's own shapes stay where they are, drawn on top. A template that
/// already has components is returned unchanged.
pub fn start_build(
    template: &Template,
    width: StrapWidth,
    axis: Axis,
    length: u32,
    part: &str,
    palette: &str,
) -> Template {
    let mut changed = template.clone();
    if changed.build.is_some() {
        return changed;
    }
    let part = part.trim();
    if changed.zone(part).is_none() {
        changed.zones.push(Zone::new(part, palette.trim()));
    }
    let part = changed
        .zone(part)
        .map(|z| z.name.clone())
        .unwrap_or_default();
    let w = width.mm();
    // Room before the start: a buckle frame is 1 width, a clip about 6.
    let origin = match axis {
        Axis::Horizontal => (MARGIN + 3 * w, (template.height / 2).max(MARGIN + w)),
        Axis::Vertical => ((template.width / 2).max(MARGIN + 2 * w), MARGIN + 7 * w),
    };
    let build = Build {
        width,
        axis,
        origin,
        components: vec![Placed::new(
            "Strap",
            0,
            Component::Strap {
                length,
                end: StrapEnd::Rounded,
                part,
                split: None,
            },
        )],
    };
    if let Some((_, _, right, bottom)) = build.extent() {
        let margin = f64::from(MARGIN);
        changed.width = changed.width.max((right + margin).ceil() as u32);
        changed.height = changed.height.max((bottom + margin).ceil() as u32);
    }
    changed.build = Some(build);
    changed
}

// ---------------------------------------------------------------------------
// Drawing in strap coordinates
// ---------------------------------------------------------------------------
//
// Components are drawn in "strap coordinates": `a` is the distance along
// the strap from its start, and sizes across are centred on the strap's
// middle line. `Pen` turns those into x/y for the build's direction, in
// fractional units; `Build::draw` shifts and rounds them at the end.

#[derive(Debug, Clone, Copy)]
enum Raw {
    Rect(f64, f64, f64, f64),
    RoundedEnd(f64, f64, f64, f64, Side),
    Triangle(f64, f64, f64, f64, Side),
    Circle(f64, f64, f64),
    RoundedRect(f64, f64, f64, f64, f64),
    Clipped(f64, f64, f64, f64, f64),
}

struct RawPiece {
    label: String,
    shape: Raw,
    fill: Fill,
    ring: Option<f64>,
}

impl RawPiece {
    /// (left, top, right, bottom), including half a ring's line outside.
    fn bounds(&self) -> (f64, f64, f64, f64) {
        let (l, t, r, b) = match self.shape {
            Raw::Rect(x, y, w, h)
            | Raw::RoundedEnd(x, y, w, h, _)
            | Raw::Triangle(x, y, w, h, _)
            | Raw::RoundedRect(x, y, w, h, _)
            | Raw::Clipped(x, y, w, h, _) => (x, y, x + w, y + h),
            Raw::Circle(cx, cy, r) => (cx - r, cy - r, cx + r, cy + r),
        };
        let extra = self.ring.map_or(0.0, |t| t / 2.0);
        (l - extra, t - extra, r + extra, b + extra)
    }

    fn to_piece(&self, dx: f64, dy: f64) -> Piece {
        // Round the edges, not position and size separately: then two pieces
        // that meet (a strap and its point, Strap A and Strap B) still meet
        // exactly after rounding. Sizes are at least 1 (a size of 0 would be
        // a problem on the maker's list).
        let edge = |v: f64, d: f64| (v + d).round().max(0.0) as u32;
        let span = |from: f64, len: f64, d: f64| {
            let start = edge(from, d);
            (start, edge(from + len, d).saturating_sub(start).max(1))
        };
        let boxed = |x: f64, y: f64, w: f64, h: f64| {
            let (x, w) = span(x, w, dx);
            let (y, h) = span(y, h, dy);
            (x, y, w, h)
        };
        let shape = match self.shape {
            Raw::Rect(x, y, w, h) => {
                let (x, y, w, h) = boxed(x, y, w, h);
                Shape::Rect { x, y, w, h }
            }
            Raw::RoundedEnd(x, y, w, h, end) => {
                let (x, y, w, h) = boxed(x, y, w, h);
                Shape::RoundedEnd { x, y, w, h, end }
            }
            Raw::Triangle(x, y, w, h, points) => {
                let (x, y, w, h) = boxed(x, y, w, h);
                Shape::Triangle { x, y, w, h, points }
            }
            Raw::Circle(cx, cy, r) => Shape::Circle {
                cx: edge(cx, dx),
                cy: edge(cy, dy),
                r: r.round().max(1.0) as u32,
            },
            Raw::RoundedRect(x, y, w, h, r) => {
                let (x, y, w, h) = boxed(x, y, w, h);
                Shape::RoundedRect {
                    x,
                    y,
                    w,
                    h,
                    r: r.round() as u32,
                }
            }
            Raw::Clipped(x, y, w, h, cut) => {
                let (x, y, w, h) = boxed(x, y, w, h);
                Shape::Clipped {
                    x,
                    y,
                    w,
                    h,
                    cut: cut.round() as u32,
                }
            }
        };
        Piece {
            label: self.label.clone(),
            shape,
            fill: self.fill.clone(),
            ring: self.ring.map(|t| t.round().max(1.0) as u32),
        }
    }
}

/// A box along the strap: from `a`, `len` long, `across` wide (centred).
#[derive(Clone, Copy)]
struct Span {
    a: f64,
    len: f64,
    across: f64,
}

fn span(a: f64, len: f64, across: f64) -> Span {
    Span { a, len, across }
}

struct Pen {
    axis: Axis,
    /// The strap width in units.
    w: f64,
    out: Vec<RawPiece>,
}

impl Pen {
    /// x, y, width, height of a span.
    fn boxed(&self, s: Span) -> (f64, f64, f64, f64) {
        match self.axis {
            Axis::Horizontal => (s.a, -s.across / 2.0, s.len, s.across),
            Axis::Vertical => (-s.across / 2.0, s.a, s.across, s.len),
        }
    }

    /// The side the strap runs toward (its tail), or back toward its start.
    fn side(&self, forward: bool) -> Side {
        match (self.axis, forward) {
            (Axis::Horizontal, true) => Side::Right,
            (Axis::Horizontal, false) => Side::Left,
            (Axis::Vertical, true) => Side::Bottom,
            (Axis::Vertical, false) => Side::Top,
        }
    }

    fn push(&mut self, label: String, shape: Raw, fill: &Fill, ring: Option<f64>) {
        self.out.push(RawPiece {
            label,
            shape,
            fill: fill.clone(),
            ring,
        });
    }

    fn rect(&mut self, label: String, s: Span, fill: &Fill) {
        let (x, y, w, h) = self.boxed(s);
        self.push(label, Raw::Rect(x, y, w, h), fill, None);
    }

    fn rounded_end(
        &mut self,
        label: String,
        s: Span,
        forward: bool,
        fill: &Fill,
        ring: Option<f64>,
    ) {
        let (x, y, w, h) = self.boxed(s);
        let end = self.side(forward);
        self.push(label, Raw::RoundedEnd(x, y, w, h, end), fill, ring);
    }

    fn triangle(&mut self, label: String, s: Span, fill: &Fill) {
        let (x, y, w, h) = self.boxed(s);
        let points = self.side(true);
        self.push(label, Raw::Triangle(x, y, w, h, points), fill, None);
    }

    fn rounded_rect(&mut self, label: String, s: Span, r: f64, fill: &Fill, ring: Option<f64>) {
        let (x, y, w, h) = self.boxed(s);
        self.push(label, Raw::RoundedRect(x, y, w, h, r), fill, ring);
    }

    fn clipped(&mut self, label: String, s: Span, cut: f64, fill: &Fill) {
        let (x, y, w, h) = self.boxed(s);
        self.push(label, Raw::Clipped(x, y, w, h, cut), fill, None);
    }

    /// A circle centred on the strap's middle line at `a`.
    fn circle(&mut self, label: String, a: f64, r: f64, fill: &Fill, ring: Option<f64>) {
        let (cx, cy) = match self.axis {
            Axis::Horizontal => (a, 0.0),
            Axis::Vertical => (0.0, a),
        };
        self.push(label, Raw::Circle(cx, cy, r), fill, ring);
    }

    /// A maker's own design: each of its shapes scaled by the ratio of this
    /// strap's width to the design's, moved so the design's anchor (its
    /// canvas centre) sits at `at` on the strap's middle line, and turned
    /// for a strap that hangs down. A slot becomes the part that fills it; a
    /// slot with no part keeps its own name, which the template's checks
    /// then report ("uses the part \"Main\", which doesn't exist").
    fn custom(&mut self, placed: &Placed, design: &CustomDesign, slots: &[(String, String)]) {
        let k = self.w / f64::from(design.drawn_at.mm());
        let (ax, ay) = crate::designs::anchor(&design.drawing);
        let at = f64::from(placed.at);
        // Design x is along the strap, y across it.
        let along = |x: u32| at + (f64::from(x) - f64::from(ax)) * k;
        let across = |y: u32| (f64::from(y) - f64::from(ay)) * k;
        let size = |n: u32| f64::from(n) * k;
        let vertical = self.axis == Axis::Vertical;
        // On a vertical strap, along is y and across is x (a transpose).
        let place = |x: f64, y: f64, w: f64, h: f64| {
            if vertical { (y, x, h, w) } else { (x, y, w, h) }
        };
        let turn = |side: Side| {
            if !vertical {
                return side;
            }
            match side {
                Side::Left => Side::Top,
                Side::Right => Side::Bottom,
                Side::Top => Side::Left,
                Side::Bottom => Side::Right,
            }
        };
        for piece in &design.drawing.pieces {
            let shape = match piece.shape {
                Shape::Rect { x, y, w, h } => {
                    let (x, y, w, h) = place(along(x), across(y), size(w), size(h));
                    Raw::Rect(x, y, w, h)
                }
                Shape::RoundedEnd { x, y, w, h, end } => {
                    let (x, y, w, h) = place(along(x), across(y), size(w), size(h));
                    Raw::RoundedEnd(x, y, w, h, turn(end))
                }
                Shape::Triangle { x, y, w, h, points } => {
                    let (x, y, w, h) = place(along(x), across(y), size(w), size(h));
                    Raw::Triangle(x, y, w, h, turn(points))
                }
                Shape::Circle { cx, cy, r } => {
                    let (x, y, _, _) = place(along(cx), across(cy), 0.0, 0.0);
                    Raw::Circle(x, y, size(r))
                }
                Shape::RoundedRect { x, y, w, h, r } => {
                    let (x, y, w, h) = place(along(x), across(y), size(w), size(h));
                    Raw::RoundedRect(x, y, w, h, size(r))
                }
                Shape::Clipped { x, y, w, h, cut } => {
                    let (x, y, w, h) = place(along(x), across(y), size(w), size(h));
                    Raw::Clipped(x, y, w, h, size(cut))
                }
            };
            let fill = match &piece.fill {
                Fill::Zone(slot) => Fill::Zone(
                    slots
                        .iter()
                        .find(|(s, _)| crate::models::same_name(s, slot))
                        .map_or_else(|| slot.clone(), |(_, part)| part.clone()),
                ),
                fixed @ Fill::Fixed(_) => fixed.clone(),
            };
            let label = format!("{} · {}", placed.label, piece.label);
            self.push(label, shape, &fill, piece.ring.map(size));
        }
    }

    /// The thickness of metal rings (D-rings, buckle frames).
    fn wire(&self) -> f64 {
        (self.w * 0.14).max(1.5)
    }

    fn rivet_r(&self) -> f64 {
        (self.w * 0.17).max(1.5)
    }

    fn component(&mut self, placed: &Placed) {
        let w = self.w;
        let a = f64::from(placed.at);
        let name = |sub: &str| {
            if sub.is_empty() {
                placed.label.clone()
            } else {
                format!("{} · {sub}", placed.label)
            }
        };
        let part = |name: &str| Fill::Zone(name.to_string());
        let fixed = |hex: &str| Fill::Fixed(Hex::parse(hex).expect("component colors are valid"));

        match &placed.component {
            Component::Strap {
                length,
                end,
                part: part_a,
                split,
            } => {
                let length = f64::from(*length);
                // The last piece carries the end's shape (and B's color).
                let (first, last_start, last_fill, last_name) = match split {
                    Some(split) => {
                        let at = f64::from(split.at).min(length);
                        (Some(at), at, part(&split.part), name("B"))
                    }
                    None => (None, 0.0, part(part_a), name("")),
                };
                if let Some(len) = first {
                    self.rect(name("A"), span(a, len, w), &part(part_a));
                }
                let last = span(a + last_start, length - last_start, w);
                match end {
                    StrapEnd::Square => self.rect(last_name, last, &last_fill),
                    StrapEnd::Rounded => self.rounded_end(last_name, last, true, &last_fill, None),
                    StrapEnd::Pointed => {
                        let point = (w * 0.9).min(last.len);
                        let body = span(last.a, last.len - point, w);
                        self.rect(last_name.clone(), body, &last_fill);
                        let tip = span(last.a + body.len, point, w);
                        self.triangle(format!("{last_name} · point"), tip, &last_fill);
                    }
                }
            }
            Component::ClassicBuckle { hardware } => {
                // The frame sits just before the strap's start; the tongue
                // lies across it on the middle line.
                let frame = span(a - w, w, w * 1.5);
                self.rounded_rect(name("frame"), frame, w * 0.3, hardware, Some(self.wire()));
                let tongue = span(a - w, w * 0.75, self.wire());
                self.rect(name("tongue"), tongue, hardware);
            }
            Component::QuickRelease { half, hardware } => match half {
                Half::Start => {
                    let body = span(a - w * 1.7, w * 1.7, w * 1.45);
                    self.rounded_rect(name(""), body, w * 0.35, hardware, None);
                }
                Half::End => {
                    let body = span(a, w * 1.7, w * 1.45);
                    self.clipped(name(""), body, w * 0.45, hardware);
                }
            },
            Component::DRing { hardware } => {
                let r = self.rivet_r();
                self.circle(name("rivet 1"), a - w * 1.6, r, hardware, None);
                self.circle(name("rivet 2"), a - w * 0.7, r, hardware, None);
                // A "D": straight bar at the fold, round side toward the tail.
                let ring = span(a, w * 0.9, w * 1.7);
                self.rounded_end(name(""), ring, true, hardware, Some(self.wire()));
            }
            Component::Keeper { part: keeper } => {
                let loop_ = span(a, w * 0.75, w * 1.3);
                self.rounded_rect(name(""), loop_, w * 0.2, &part(keeper), None);
            }
            Component::Nameplate {
                part: plate,
                hardware,
            } => {
                self.clipped(name(""), span(a, w * 3.0, w * 0.78), w * 0.14, &part(plate));
                let r = (w * 0.12).max(1.0);
                self.circle(name("rivet 1"), a + w * 0.35, r, hardware, None);
                self.circle(name("rivet 2"), a + w * 2.65, r, hardware, None);
            }
            Component::TipOverlay {
                length,
                part: tip,
                hardware,
            } => {
                let length = f64::from(*length);
                self.rounded_end(name(""), span(a, length, w), true, &part(tip), None);
                let r = self.rivet_r();
                self.circle(name("rivet 1"), a + length * 0.45, r, hardware, None);
                self.circle(name("rivet 2"), a + length * 0.7, r, hardware, None);
            }
            Component::FiMount {
                keeper_a,
                keeper_b,
                hardware,
            } => {
                let half = FI_LENGTH / 2.0;
                let keeper_len = w * 2.3 + 6.0;
                let r = self.rivet_r();
                // Each keeper reaches under its bracket, on either side.
                let a_start = a - half - keeper_len + 3.0;
                let keeper = |start| span(start, keeper_len, w + 3.0);
                self.clipped(name("keeper A"), keeper(a_start), w * 0.28, &part(keeper_a));
                self.circle(
                    name("keeper A rivet 1"),
                    a_start + w * 0.55,
                    r,
                    hardware,
                    None,
                );
                self.circle(
                    name("keeper A rivet 2"),
                    a_start + w * 1.3,
                    r,
                    hardware,
                    None,
                );
                let b_start = a + half - 3.0;
                let b_end = b_start + keeper_len;
                self.clipped(name("keeper B"), keeper(b_start), w * 0.28, &part(keeper_b));
                self.circle(name("keeper B rivet 1"), b_end - w * 1.3, r, hardware, None);
                self.circle(
                    name("keeper B rivet 2"),
                    b_end - w * 0.55,
                    r,
                    hardware,
                    None,
                );
                let module = span(a - half, FI_LENGTH, FI_ACROSS);
                self.rounded_rect(name("tracker"), module, 4.0, &fixed(FI_BLACK), None);
                for (sub, start) in [("bracket A", a - half - 5.0), ("bracket B", a + half - 1.0)] {
                    let bracket = span(start, 6.0, FI_ACROSS + 6.0);
                    self.rounded_rect(name(sub), bracket, 2.0, &fixed(FI_BRACKET), Some(2.0));
                }
            }
            Component::Rivet { hardware } => {
                self.circle(name(""), a, self.rivet_r(), hardware, None);
            }
            Component::HoleRow { count } => {
                let r = (w * 0.13).max(1.0);
                for i in 0..*count {
                    let label = name(&format!("hole {}", i + 1));
                    self.circle(label, a + f64::from(i) * w * 1.25, r, &fixed(HOLE), None);
                }
            }
            Component::Clip { hardware } => {
                // From the strap outward: a ring, the swivel, the clip.
                let ring_r = w * 0.55;
                self.circle(
                    name("ring"),
                    a - ring_r,
                    ring_r,
                    hardware,
                    Some(self.wire()),
                );
                let swivel = span(a - w * 1.1 - w * 0.6, w * 0.6, w * 0.45);
                self.rect(name("swivel"), swivel, &fixed(SWIVEL));
                let body = span(swivel.a - w * 3.9, w * 3.9, w * 1.1);
                self.rounded_end(name(""), body, false, hardware, None);
            }
            Component::Handle { part: strap } => {
                // The strap folded into a loop: a ring as thick as the strap.
                let loop_ = span(a, w * 7.0, w * 2.6);
                self.rounded_rect(name(""), loop_, w * 1.3, &part(strap), Some(w));
            }
            Component::Custom { design, slots } => self.custom(placed, design, slots),
        }
    }
}

// ---------------------------------------------------------------------------
// Ready-made builds: the component examples and starters
// ---------------------------------------------------------------------------

fn hw() -> Fill {
    Fill::Zone("Hardware".into())
}

fn strap(length: u32, end: StrapEnd, split: Option<u32>) -> Component {
    Component::Strap {
        length,
        end,
        part: if split.is_some() { "Strap A" } else { "Strap" }.into(),
        split: split.map(|at| Split {
            at,
            part: "Strap B".into(),
        }),
    }
}

fn tip(length: u32) -> Component {
    Component::TipOverlay {
        length,
        part: "Tip".into(),
        hardware: hw(),
    }
}

/// A classic buckle collar: one strap, buckle, keeper, D-ring, holes; two
/// tone adds a tip overlay at the buckle end.
pub fn classic_collar(width: StrapWidth, two_tone: bool) -> Build {
    let mut components = vec![Placed::new("Strap", 0, strap(360, StrapEnd::Pointed, None))];
    if two_tone {
        components.push(Placed::new("Tip", 0, tip(100)));
    }
    components.extend([
        Placed::new("Buckle", 0, Component::ClassicBuckle { hardware: hw() }),
        Placed::new(
            "Keeper",
            22,
            Component::Keeper {
                part: "Keeper".into(),
            },
        ),
        Placed::new("D-ring", 120, Component::DRing { hardware: hw() }),
        Placed::new("Holes", 250, Component::HoleRow { count: 5 }),
    ]);
    Build::new(width, Axis::Horizontal, components)
}

/// A Fi-compatible classic collar: Strap A (buckle, strapkeeper, D-ring,
/// nameplate) and Strap B (tail with holes), joined through the Fi tracker.
pub fn fi_classic_collar(width: StrapWidth) -> Build {
    let fi_at = 230;
    Build::new(
        width,
        Axis::Horizontal,
        vec![
            Placed::new("Strap", 0, strap(440, StrapEnd::Rounded, Some(fi_at))),
            Placed::new("Buckle", 0, Component::ClassicBuckle { hardware: hw() }),
            Placed::new(
                "Strapkeeper",
                28,
                Component::Keeper {
                    part: "Strapkeeper".into(),
                },
            ),
            Placed::new("D-ring", 80, Component::DRing { hardware: hw() }),
            Placed::new(
                "Nameplate",
                102,
                Component::Nameplate {
                    part: "Nameplate".into(),
                    hardware: hw(),
                },
            ),
            Placed::new(
                "Fi mount",
                fi_at,
                Component::FiMount {
                    keeper_a: "Fi keeper A".into(),
                    keeper_b: "Fi keeper B".into(),
                    hardware: hw(),
                },
            ),
            Placed::new("Holes", 330, Component::HoleRow { count: 5 }),
        ],
    )
}

/// A Fi-compatible quick-release collar: buckle halves at both ends, no holes.
pub fn fi_quick_release_collar(width: StrapWidth) -> Build {
    let (length, fi_at) = (400, 220);
    Build::new(
        width,
        Axis::Horizontal,
        vec![
            Placed::new("Strap", 0, strap(length, StrapEnd::Square, Some(fi_at))),
            Placed::new(
                "Buckle start",
                0,
                Component::QuickRelease {
                    half: Half::Start,
                    hardware: hw(),
                },
            ),
            Placed::new("D-ring", 80, Component::DRing { hardware: hw() }),
            Placed::new(
                "Fi mount",
                fi_at,
                Component::FiMount {
                    keeper_a: "Fi keeper A".into(),
                    keeper_b: "Fi keeper B".into(),
                    hardware: hw(),
                },
            ),
            Placed::new(
                "Tail rivet 1",
                length - 55,
                Component::Rivet { hardware: hw() },
            ),
            Placed::new(
                "Tail rivet 2",
                length - 35,
                Component::Rivet { hardware: hw() },
            ),
            Placed::new(
                "Buckle end",
                length,
                Component::QuickRelease {
                    half: Half::End,
                    hardware: hw(),
                },
            ),
        ],
    )
}

/// A leash hanging down: clip at the top, strap, handle loop at the bottom;
/// two tone adds a tip overlay below the clip (its rivets close the fold).
pub fn leash(width: StrapWidth, two_tone: bool) -> Build {
    let length = 420;
    let mut components = vec![Placed::new(
        "Strap",
        0,
        strap(length, StrapEnd::Square, None),
    )];
    if two_tone {
        components.push(Placed::new("Tip", 0, tip(90)));
    } else {
        components.push(Placed::new(
            "Clip rivet 1",
            14,
            Component::Rivet { hardware: hw() },
        ));
        components.push(Placed::new(
            "Clip rivet 2",
            30,
            Component::Rivet { hardware: hw() },
        ));
    }
    components.extend([
        Placed::new("Clip", 0, Component::Clip { hardware: hw() }),
        Placed::new(
            "Handle",
            length,
            Component::Handle {
                part: "Strap".into(),
            },
        ),
    ]);
    Build::new(width, Axis::Vertical, components)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use crate::models::{Palette, TemplateProblem};

    fn palettes() -> Vec<Palette> {
        demo::palettes()
    }

    #[test]
    fn snap_points_are_the_strap_ends_split_and_every_component() {
        let build = fi_classic_collar(StrapWidth::W5_8);
        let points = build.snap_points();
        // The strap (component 0): start, split at the Fi mount, end.
        assert_eq!(points[..3], [(0, 0), (0, 230), (0, 440)]);
        assert!(points.contains(&(5, 230)), "the Fi mount");
        assert_eq!(points.len(), 3 + build.components.len() - 1);
    }

    #[test]
    fn a_blank_template_starts_a_build_with_a_strap() {
        let blank = Template {
            name: "Blank".into(),
            width: 200,
            height: 100,
            zones: vec![],
            build: None,
            pieces: vec![],
        };
        let t = start_build(
            &blank,
            StrapWidth::W1,
            Axis::Horizontal,
            360,
            "Strap",
            "Biothane",
        );
        assert_eq!(t.zones, vec![Zone::new("Strap", "Biothane")]);
        let build = t.build.as_ref().unwrap();
        assert_eq!(build.components.len(), 1);
        assert_eq!(build.origin, (12 + 3 * 25, 50));
        // The canvas grew to fit the strap; nothing is past its edges.
        assert_eq!(t.width, 12 + 75 + 360 + 12);
        assert!(
            t.problems(&palettes()).is_empty(),
            "{:?}",
            t.problems(&palettes())
        );

        // A leash hangs down, with room above for a clip.
        let t = start_build(
            &blank,
            StrapWidth::W5_8,
            Axis::Vertical,
            420,
            "Strap",
            "Biothane",
        );
        assert_eq!(t.build.as_ref().unwrap().origin, (100, 12 + 7 * 16));
        assert!(t.height >= 12 + 112 + 420);

        // An existing part is used (any case), not added again.
        let mut drawn = blank.clone();
        drawn.zones.push(Zone::new("Body", "Biothane"));
        let t = start_build(
            &drawn,
            StrapWidth::W1,
            Axis::Horizontal,
            300,
            "body",
            "Other",
        );
        assert_eq!(t.zones.len(), 1);
        assert_eq!(t.build.as_ref().unwrap().parts()[0].0, "Body");

        // Already built: unchanged.
        let built =
            classic_collar(StrapWidth::W1, false).template("C", "Biothane", "Hardware finish");
        assert_eq!(
            start_build(&built, StrapWidth::W1, Axis::Vertical, 9, "X", "Y"),
            built
        );
    }

    #[test]
    fn a_custom_component_is_scaled_to_the_strap_and_turned_for_a_leash() {
        let custom = |axis, origin| Build {
            width: StrapWidth::W1, // 25 mm: 25/16 times the design
            axis,
            origin,
            components: vec![Placed::new(
                "Tri",
                100,
                Component::Custom {
                    design: crate::fixtures::triangle_design(),
                    slots: vec![("Main".into(), "Strap".into())],
                },
            )],
        };
        let across = custom(Axis::Horizontal, (0, 50)).pieces();
        assert_eq!(across.len(), 1);
        assert_eq!(across[0].label, "Tri · Point");
        assert_eq!(
            across[0].fill,
            Fill::Zone("Strap".into()),
            "the slot's part"
        );
        // 16 × 16 at 5/8" is 25 × 25 at 1", its middle on the anchor (at 100).
        assert_eq!(
            across[0].shape,
            Shape::Triangle {
                x: 88,
                y: 38,
                w: 25,
                h: 25,
                points: Side::Right
            }
        );
        // Hanging down: along is y, and the point turns to the bottom.
        let down = custom(Axis::Vertical, (50, 0)).pieces();
        assert_eq!(
            down[0].shape,
            Shape::Triangle {
                x: 38,
                y: 88,
                w: 25,
                h: 25,
                points: Side::Bottom
            }
        );
        // An unfilled slot keeps its name, so the template's checks name it.
        let mut empty = custom(Axis::Horizontal, (0, 50));
        if let Component::Custom { slots, .. } = &mut empty.components[0].component {
            slots.clear();
        }
        assert_eq!(empty.pieces()[0].fill, Fill::Zone("Main".into()));
    }

    #[test]
    fn nothing_sits_on_the_pointed_tip_or_the_rounded_end() {
        // The classic collar at 1": its holes used to reach onto the point.
        for width in StrapWidth::ALL {
            for (two_tone, end_room) in [(false, 0.9), (true, 0.9)] {
                let mut build = classic_collar(width, two_tone);
                build.keep_on_strap();
                let w = f64::from(width.mm());
                let tip_starts = (360.0 - w * end_room).round() as u32;
                let holes = build
                    .components
                    .iter()
                    .position(|p| p.label == "Holes")
                    .unwrap();
                for (_, piece) in build
                    .pieces_by_component()
                    .into_iter()
                    .filter(|(i, _)| *i == holes)
                {
                    let (_, _, right, _) = piece.shape.bounds();
                    assert!(
                        right <= tip_starts + 1,
                        "{width:?}: hole ends at {right}, tip starts at {tip_starts}"
                    );
                }
            }
        }
    }

    fn all_builds(width: StrapWidth) -> Vec<(&'static str, Build)> {
        vec![
            ("classic", classic_collar(width, false)),
            ("two tone collar", classic_collar(width, true)),
            ("fi classic", fi_classic_collar(width)),
            ("fi quick release", fi_quick_release_collar(width)),
            ("leash", leash(width, false)),
            ("two tone leash", leash(width, true)),
        ]
    }

    /// The build fitted to its canvas: (pieces, canvas width, height).
    fn drawn(mut build: Build) -> (Vec<Piece>, u32, u32) {
        let (w, h) = build.fit();
        (build.pieces(), w, h)
    }

    #[test]
    fn widths_round_trip_and_read_in_inches() {
        for width in StrapWidth::ALL {
            assert_eq!(StrapWidth::from_key(width.key()), Some(width));
        }
        assert_eq!(StrapWidth::W5_8.label(), "5/8\" (16 mm)");
        assert_eq!(StrapWidth::from_key("7/8"), None);
        // Widest last: the list is in order.
        assert!(StrapWidth::ALL.windows(2).all(|p| p[0].mm() < p[1].mm()));
    }

    #[test]
    fn every_example_at_every_width_is_ready_for_customers() {
        for width in StrapWidth::ALL {
            for (what, build) in all_builds(width) {
                let t = build.template("Test", demo::BIOTHANE, demo::HARDWARE);
                assert_eq!(t.problems(&palettes()), vec![], "{what} at {}", width.key());
            }
        }
    }

    #[test]
    fn a_wider_strap_makes_every_part_bigger() {
        let size = |width: StrapWidth, label: &str| {
            let (pieces, ..) = drawn(classic_collar(width, false));
            let piece = pieces.iter().find(|p| p.label == label).unwrap();
            let (l, t, r, b) = piece.shape.bounds();
            (r - l, b - t)
        };
        for label in ["Strap", "Keeper", "D-ring", "Buckle · frame"] {
            let (narrow, wide) = (size(StrapWidth::W3_8, label), size(StrapWidth::W1, label));
            assert!(
                wide.1 > narrow.1,
                "{label} grows across: {narrow:?} → {wide:?}"
            );
        }
        // The strap itself is exactly the width, across.
        assert_eq!(size(StrapWidth::W3_4, "Strap").1, 19);
        // Its length (body plus point) is a drawing length: it doesn't change.
        let total = |width| size(width, "Strap").0 + size(width, "Strap · point").0;
        assert_eq!(total(StrapWidth::W3_8), total(StrapWidth::W1));
    }

    #[test]
    fn the_fi_collar_has_the_parts_a_maker_offers() {
        let parts: Vec<String> = fi_classic_collar(StrapWidth::W3_4)
            .parts()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            parts,
            [
                "Strap A",
                "Strap B",
                "Hardware",
                "Strapkeeper",
                "Nameplate",
                "Fi keeper A",
                "Fi keeper B"
            ]
        );
        let t = fi_classic_collar(StrapWidth::W3_4).template("Fi", "Biothane", "Hardware finish");
        let palette = |zone: &str| t.zone(zone).unwrap().palette.clone();
        assert_eq!(palette("Strap B"), "Biothane");
        assert_eq!(palette("Hardware"), "Hardware finish");
        // The tracker itself is a fixed color, not a customer choice.
        let pieces = t.drawn_pieces();
        let tracker = pieces
            .iter()
            .find(|p| p.label == "Fi mount · tracker")
            .unwrap();
        assert!(matches!(tracker.fill, Fill::Fixed(_)));
    }

    #[test]
    fn a_split_strap_is_two_pieces_meeting_at_the_split() {
        let (pieces, ..) = drawn(fi_quick_release_collar(StrapWidth::W1));
        let a = pieces.iter().find(|p| p.label == "Strap · A").unwrap();
        let b = pieces.iter().find(|p| p.label == "Strap · B").unwrap();
        assert_eq!(a.fill, Fill::Zone("Strap A".into()));
        assert_eq!(b.fill, Fill::Zone("Strap B".into()));
        let (_, _, a_right, _) = a.shape.bounds();
        let (b_left, ..) = b.shape.bounds();
        assert_eq!(a_right, b_left);
    }

    #[test]
    fn components_sit_where_they_are_placed_along_the_strap() {
        // Moving a keeper 40 along the strap moves only the keeper, by 40.
        let mut build = classic_collar(StrapWidth::W5_8, false);
        build.fit();
        let before = build.pieces();
        build.components[2].at += 40;
        let after = build.pieces();
        for (old, new) in before.iter().zip(&after) {
            let (ol, ot, ..) = old.shape.bounds();
            let (nl, nt, ..) = new.shape.bounds();
            if old.label == "Keeper" {
                assert_eq!((nl, nt), (ol + 40, ot));
            } else {
                assert_eq!(old, new, "{} didn't move", old.label);
            }
        }
    }

    #[test]
    fn a_leash_runs_down_the_canvas() {
        let t = leash(StrapWidth::W5_8, false).template("Leash", "Biothane", "Hardware finish");
        assert!(t.height > t.width * 3, "{}×{}", t.width, t.height);
        let pieces = t.drawn_pieces();
        let clip = pieces.iter().find(|p| p.label == "Clip").unwrap();
        let handle = pieces.iter().find(|p| p.label == "Handle").unwrap();
        assert!(
            clip.shape.bounds().1 < handle.shape.bounds().1,
            "clip above handle"
        );
        assert_eq!(
            handle.ring,
            Some(16),
            "the handle loop is the strap, folded"
        );
    }

    #[test]
    fn everything_fits_inside_the_canvas_with_a_margin() {
        for width in StrapWidth::ALL {
            for (what, build) in all_builds(width) {
                let (pieces, cw, ch) = drawn(build.clone());
                let (mut left, mut top) = (u32::MAX, u32::MAX);
                for p in &pieces {
                    let (l, t, r, b) = p.shape.bounds();
                    (left, top) = (left.min(l), top.min(t));
                    assert!(r <= cw && b <= ch, "{what}: {} fits", p.label);
                }
                assert!(
                    left >= MARGIN - 3 && top >= MARGIN - 3,
                    "{what}: margin {left},{top}"
                );
                // TemplateProblem::OutsideCanvas would also say so.
                let t = build.template("T", "Biothane", "Hardware finish");
                assert!(
                    !t.problems(&palettes())
                        .iter()
                        .any(|p| matches!(p, TemplateProblem::OutsideCanvas(_)))
                );
            }
        }
    }

    #[test]
    fn changing_the_width_redraws_every_component_and_refits_the_canvas() {
        let t = fi_classic_collar(StrapWidth::W5_8).template("Fi", "Biothane", "Hardware finish");
        let wide = change_width(&t, StrapWidth::W1_1_2);
        assert_eq!(wide.build.as_ref().unwrap().width, StrapWidth::W1_1_2);
        assert!(wide.height > t.height, "taller for a wider strap");
        // Everything still fits, and nothing is wrong.
        assert_eq!(wide.problems(&palettes()), vec![]);
        // The holes (spaced for the wide strap) slid back onto the tail.
        let holes = |t: &Template| t.build.as_ref().unwrap().components[6].at;
        assert!(holes(&wide) < holes(&t));
        // And back again: the canvas shrinks to fit (no custom shapes).
        let back = change_width(&wide, StrapWidth::W5_8);
        assert_eq!((back.width, back.height), (t.width, t.height));
        assert_eq!(back.problems(&palettes()), vec![]);
    }

    #[test]
    fn custom_shapes_stay_lined_up_when_the_width_changes() {
        let mut t =
            classic_collar(StrapWidth::W3_8, false).template("C", "Biothane", "Hardware finish");
        let origin = t.build.as_ref().unwrap().origin;
        // A custom tag just below the strap's start.
        t.pieces.push(Piece::new(
            "Tag",
            Shape::Circle {
                cx: origin.0 + 20,
                cy: origin.1 + 12,
                r: 5,
            },
            Fill::Zone("Hardware".into()),
        ));
        let wide = change_width(&t, StrapWidth::W1_1_2);
        let new_origin = wide.build.as_ref().unwrap().origin;
        let (dx, dy) = (new_origin.0 - origin.0, new_origin.1 - origin.1);
        assert!(dy > 0, "the wider buckle needed room at the top");
        // The tag moved exactly as much as the strap's start did.
        assert_eq!(
            wide.pieces[0].shape,
            Shape::Circle {
                cx: origin.0 + 20 + dx,
                cy: origin.1 + 12 + dy,
                r: 5
            }
        );
        assert!(wide.problems(&palettes()).is_empty());
        // The canvas only grows while custom shapes are there.
        assert!(wide.width >= t.width && wide.height >= t.height);
    }

    #[test]
    fn a_template_without_a_build_is_left_alone() {
        let t = crate::fixtures::leash();
        assert_eq!(change_width(&t, StrapWidth::W1), t);
    }

    #[test]
    fn components_past_the_end_of_the_strap_are_listed_or_slid_back() {
        // At 1.5" the five holes (spaced by the width) run off the tail…
        let mut build = fi_classic_collar(StrapWidth::W1_1_2);
        assert_eq!(build.off_the_strap(), ["Holes"]);
        let mut t = build.clone();
        t.fit();
        let t = Template {
            build: Some(t),
            ..fi_classic_collar(StrapWidth::W5_8).template("Fi", "Biothane", "Hardware finish")
        };
        assert!(
            t.problems(&palettes())
                .contains(&TemplateProblem::OffTheStrap("Holes".into()))
        );
        // …until they slide back onto it.
        build.keep_on_strap();
        assert!(build.off_the_strap().is_empty());
        // A rivet placed beyond the strap's start; the buckle there is fine.
        let mut build = classic_collar(StrapWidth::W5_8, false);
        build.components.push(Placed::new(
            "Stray rivet",
            400,
            Component::Rivet { hardware: hw() },
        ));
        assert_eq!(build.off_the_strap(), ["Stray rivet"]);
        assert!(
            classic_collar(StrapWidth::W5_8, false)
                .off_the_strap()
                .is_empty()
        );
    }
}
