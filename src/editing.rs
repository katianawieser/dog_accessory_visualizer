//! Changing a template from the editor's forms. Pure: the template and the
//! form's rows in, a new template (or every problem) out.
//!
//! - **Parts** (zones, M4a): name and palette of each part the customer colors.
//! - **Shapes** (pieces, M4b): every shape in one table, saved whole.
//!
//! ## Parts
//!
//! The form shows one row per part (name, palette, a "remove" box) plus an
//! empty row to add one. Each row also carries the part's *original* name in
//! a hidden field. That's how a rename is told apart from "remove Tip, add
//! Toe": the pieces that used "Tip" follow the rename to "Toe".

use crate::models::{
    Fill, Hex, Palette, Piece, Shape, Side, Template, Zone, find_palette, same_name,
};

/// Largest number a size or position box takes: far bigger than any leash
/// drawing needs, small enough that a typo (an extra zero or three) is caught.
pub const MAX_SIZE: u32 = 5000;

/// One row of the parts form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartRow {
    /// The part's name when the page was shown; empty for the "add" row.
    pub original: String,
    pub name: String,
    pub palette: String,
    pub remove: bool,
}

impl PartRow {
    /// The rows that show a template's parts as they are.
    pub fn of(template: &Template) -> Vec<PartRow> {
        template
            .zones
            .iter()
            .map(|z| PartRow {
                original: z.name.clone(),
                name: z.name.clone(),
                palette: z.palette.clone(),
                remove: false,
            })
            .collect()
    }
}

/// What part `zone` colors: the components that use it (by label), then
/// the custom shapes (by label).
pub fn pieces_using<'a>(template: &'a Template, zone: &str) -> Vec<&'a str> {
    let mut users = template
        .build
        .as_ref()
        .map(|b| b.using(zone))
        .unwrap_or_default();
    users.extend(
        template
            .pieces
            .iter()
            .filter(|p| matches!(&p.fill, Fill::Zone(z) if same_name(z, zone)))
            .map(|p| p.label.as_str()),
    );
    users
}

/// The template with its parts as the form says, or every problem in the
/// maker's words (and the template unchanged).
pub fn apply_parts(
    template: &Template,
    rows: &[PartRow],
    palettes: &[Palette],
) -> Result<Template, Vec<String>> {
    let mut problems = Vec::new();
    let mut zones: Vec<Zone> = Vec::new();
    // (old name, new name) for parts that were renamed.
    let mut renames: Vec<(&str, &str)> = Vec::new();

    for row in rows {
        let (original, name) = (row.original.trim(), row.name.trim());
        let is_new = original.is_empty();
        if is_new && (name.is_empty() || row.remove) {
            continue; // the empty "add a part" row
        }
        if !is_new && template.zone(original).is_none() {
            problems.push(format!(
                "The part \"{original}\" was changed elsewhere; reload the page and try again."
            ));
            continue;
        }
        if row.remove {
            let users = pieces_using(template, original);
            if !users.is_empty() {
                problems.push(format!(
                    "\"{original}\" can't be removed while these use it: {}. Change or \
                     remove them first.",
                    users.join(", ")
                ));
                // Keep it, so the other checks still see it.
                zones.push(Zone::new(original, &row.palette));
            }
            continue;
        }
        if name.is_empty() {
            problems.push(format!("The part \"{original}\" needs a name."));
            continue;
        }
        if zones.iter().any(|z| same_name(&z.name, name)) {
            problems.push(format!("There are two parts called \"{name}\"."));
            continue;
        }
        if find_palette(palettes, &row.palette).is_none() {
            problems.push(format!("Choose which palette \"{name}\" offers."));
        }
        if !is_new && original != name {
            renames.push((original, name));
        }
        zones.push(Zone::new(name, row.palette.trim()));
    }

    if !problems.is_empty() {
        return Err(problems);
    }
    let mut changed = template.clone();
    changed.zones = zones;
    // Each name is looked up once, among the OLD names, so a swap (Strap ↔
    // Tip) doesn't rename twice.
    let rename = |zone: &mut String| {
        if let Some((_, new)) = renames.iter().find(|(old, _)| same_name(old, zone)) {
            *zone = new.to_string();
        }
    };
    for piece in &mut changed.pieces {
        if let Fill::Zone(zone) = &mut piece.fill {
            rename(zone);
        }
    }
    if let Some(build) = &mut changed.build {
        for placed in &mut build.components {
            placed
                .component
                .part_names_mut()
                .into_iter()
                .for_each(rename);
        }
    }
    Ok(changed)
}

// ---------------------------------------------------------------------------
// Shapes (M4b)
// ---------------------------------------------------------------------------
//
// One row per shape, in drawing order (later rows on top). "Add a shape"
// appends a ready-made row ([`add_row`]); there's no blank row to fill in,
// because a half-filled blank row had to be either refused or silently
// skipped, and skipping it lost a maker's work without a word. Shapes have no identity of their own (the whole list is saved
// at once, `Repository::update_template`), so a row is just what it shows.
//
// Every shape kind shares the same columns. A circle uses X, Y (its center)
// and Radius; the others use X, Y (top-left corner), Width and Height, and a
// rounded end or triangle also uses Side. Unused boxes are kept as typed and
// ignored, so switching a row's shape and back loses nothing.

/// A choice in a shape row's select: form value, label, and the boxes it
/// uses (space separated, as the page's `data-uses` attribute).
pub struct RowChoice {
    pub value: &'static str,
    pub label: &'static str,
    pub uses: &'static str,
}

/// The shape choices. The value is also the database's word. `uses` is the
/// one place that says which boxes a shape reads: `apply_pieces` reads
/// exactly these (a test checks),
/// the page greys out the others, and the editor script (M4c) re-greys them
/// when the shape changes, reading this list from the page.
pub const SHAPES: [RowChoice; 6] = [
    RowChoice {
        value: "rect",
        label: "Rectangle",
        uses: "x y w h",
    },
    RowChoice {
        value: "rounded_end",
        label: "Rounded end",
        uses: "x y w h side",
    },
    RowChoice {
        value: "triangle",
        label: "Triangle",
        uses: "x y w h side",
    },
    RowChoice {
        value: "circle",
        label: "Circle",
        uses: "x y r",
    },
    // The Radius box is the corner radius, or how far the corners are cut.
    RowChoice {
        value: "rounded_rect",
        label: "Rounded rectangle",
        uses: "x y w h r",
    },
    RowChoice {
        value: "clipped",
        label: "Clipped corners",
        uses: "x y w h r",
    },
];

/// The box a fixed color uses (a part's color needs no box).
pub const FIXED_USES: &str = "hex";

/// The side choices for a rounded end or a triangle's point.
pub const SIDES: [(&str, &str); 4] = [
    ("top", "Top"),
    ("bottom", "Bottom"),
    ("left", "Left"),
    ("right", "Right"),
];

/// The `fill` value of a shape colored by the fixed color in `hex`.
pub const FIXED: &str = "fixed";

/// The `fill` value of a shape colored by part `zone`: `part:Strap`.
pub fn part_fill(zone: &str) -> String {
    format!("part:{zone}")
}

fn side_key(side: Side) -> &'static str {
    match side {
        Side::Top => "top",
        Side::Bottom => "bottom",
        Side::Left => "left",
        Side::Right => "right",
    }
}

fn side_of(key: &str) -> Option<Side> {
    Some(match key {
        "top" => Side::Top,
        "bottom" => Side::Bottom,
        "left" => Side::Left,
        "right" => Side::Right,
        _ => return None,
    })
}

/// One row of the shapes form, exactly as typed (so a form with a mistake
/// can be shown again without losing anything).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceRow {
    pub label: String,
    /// A key from [`SHAPES`].
    pub shape: String,
    pub x: String,
    pub y: String,
    pub w: String,
    pub h: String,
    pub r: String,
    /// A key from [`SIDES`].
    pub side: String,
    /// `part:<zone>` or [`FIXED`].
    pub fill: String,
    /// The fixed color (`#rrggbb`), used when `fill` is [`FIXED`].
    pub hex: String,
    /// Ring thickness: empty for a filled shape (M4e).
    pub ring: String,
    pub remove: bool,
}

/// The width and height of a new shape (smaller if the canvas is).
const NEW_SHAPE_SIZE: u32 = 40;

/// The fixed color offered before the maker picks one: dark grey, like holes.
const DEFAULT_HEX: &str = "#2b2b2b";

impl PieceRow {
    /// The rows that show a template's shapes as they are. The boxes a shape
    /// doesn't use get matching values (a circle's width = its diameter), so
    /// switching the shape kind starts from something sensible.
    pub fn of(template: &Template) -> Vec<PieceRow> {
        template.pieces.iter().map(PieceRow::from_piece).collect()
    }

    /// The row that shows one shape as it is.
    pub fn from_piece(piece: &Piece) -> PieceRow {
        let (shape, x, y, w, h, r, side) = match piece.shape {
            Shape::Rect { x, y, w, h } => ("rect", x, y, w, h, w.min(h) / 2, Side::Bottom),
            Shape::RoundedEnd { x, y, w, h, end } => ("rounded_end", x, y, w, h, w.min(h) / 2, end),
            Shape::Triangle { x, y, w, h, points } => {
                ("triangle", x, y, w, h, w.min(h) / 2, points)
            }
            Shape::Circle { cx, cy, r } => ("circle", cx, cy, r * 2, r * 2, r, Side::Bottom),
            Shape::RoundedRect { x, y, w, h, r } => ("rounded_rect", x, y, w, h, r, Side::Bottom),
            Shape::Clipped { x, y, w, h, cut } => ("clipped", x, y, w, h, cut, Side::Bottom),
        };
        let (fill, hex) = match &piece.fill {
            Fill::Zone(zone) => (part_fill(zone), DEFAULT_HEX.to_string()),
            Fill::Fixed(hex) => (FIXED.to_string(), hex.to_string()),
        };
        PieceRow {
            label: piece.label.clone(),
            shape: shape.into(),
            x: x.to_string(),
            y: y.to_string(),
            w: w.to_string(),
            h: h.to_string(),
            r: r.to_string(),
            side: side_key(side).into(),
            fill,
            hex,
            ring: piece.ring.map(|t| t.to_string()).unwrap_or_default(),
            remove: false,
        }
    }

    /// A new shape, for "Add a shape": labelled "Shape {number}", a square
    /// in the middle of the canvas (where it's easy to see), colored by the
    /// first part (or a fixed dark grey if there are no parts yet).
    pub fn new_shape(template: &Template, number: usize) -> PieceRow {
        let side = NEW_SHAPE_SIZE.min(template.width).min(template.height);
        let x = template.width.saturating_sub(side) / 2;
        let y = template.height.saturating_sub(side) / 2;
        PieceRow {
            label: format!("Shape {number}"),
            shape: "rect".into(),
            x: x.to_string(),
            y: y.to_string(),
            w: side.to_string(),
            h: side.to_string(),
            r: (side / 2).to_string(),
            side: "bottom".into(),
            fill: template
                .zones
                .first()
                .map_or_else(|| FIXED.to_string(), |z| part_fill(&z.name)),
            hex: DEFAULT_HEX.into(),
            ring: String::new(),
            remove: false,
        }
    }

    /// Whether this row's shape and color use `field` ("w", "side", "hex"…),
    /// per [`SHAPES`] and [`FIXED_USES`]. An unknown shape uses nothing.
    pub fn uses(&self, field: &str) -> bool {
        let shape = SHAPES.iter().find(|c| c.value == self.shape);
        let fill = (self.fill == FIXED).then_some(FIXED_USES);
        shape
            .map(|c| c.uses)
            .into_iter()
            .chain(fill)
            .flat_map(str::split_whitespace)
            .any(|f| f == field)
    }
}

/// Append a new shape (see [`PieceRow::new_shape`]); returns its row index.
pub fn add_row(template: &Template, rows: &mut Vec<PieceRow>) -> usize {
    rows.push(PieceRow::new_shape(template, rows.len() + 1));
    rows.len() - 1
}

/// How far a duplicate is moved from the original (right and down), so it's
/// visible rather than exactly on top (the same idea as ShapeKit's paste).
pub const DUPLICATE_OFFSET: u32 = 10;

/// Put a copy of row `index` right after it ("Clip copy", moved by
/// [`DUPLICATE_OFFSET`]); returns the copy's index, or None if there's no
/// such row. Boxes that aren't numbers are copied as typed (the copy then
/// has the same problem as the original, and the form says so).
pub fn duplicate_row(rows: &mut Vec<PieceRow>, index: usize) -> Option<usize> {
    let original = rows.get(index)?;
    let shifted = |text: &str| match text.trim().parse::<u32>() {
        Ok(n) => (n + DUPLICATE_OFFSET).to_string(),
        Err(_) => text.to_string(),
    };
    let copy = PieceRow {
        label: format!("{} copy", original.label.trim()),
        x: shifted(&original.x),
        y: shifted(&original.y),
        remove: false,
        ..original.clone()
    };
    rows.insert(index + 1, copy);
    Some(index + 1)
}

/// For each piece `apply_pieces` makes from `rows`, the row it came from.
/// Removed rows make no piece, so after a removal the
/// fourth shape drawn may be the fifth row. The editor uses this to jump from
/// a shape in the drawing to its row.
pub fn row_of_each_piece(rows: &[PieceRow]) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, r)| !r.remove)
        .map(|(i, _)| i)
        .collect()
}

/// Move a row one place up or down, as asked by an arrow button: `up:3`
/// or `down:3` (row index). Returns whether anything moved. Asking to move
/// past either end does nothing.
pub fn move_row(rows: &mut [PieceRow], request: &str) -> bool {
    let Some((direction, index)) = request.split_once(':') else {
        return false;
    };
    let Ok(index) = index.parse::<usize>() else {
        return false;
    };
    let other = match direction {
        "up" => index.checked_sub(1),
        "down" => index.checked_add(1),
        _ => None,
    };
    match other {
        Some(other) if index < rows.len() && other < rows.len() => {
            rows.swap(index, other);
            true
        }
        _ => false,
    }
}

/// The template with its shapes as the form says, or every problem in the
/// maker's words. Rows are numbered from 1 in messages, as on the page.
///
/// Only what can't be saved at all is refused here (a box that isn't a
/// number, a missing label, a part that doesn't exist). A shape outside the
/// canvas or of zero size saves fine: it's a draft, and
/// [`Template::problems`] lists it on the page.
pub fn apply_pieces(template: &Template, rows: &[PieceRow]) -> Result<Template, Vec<String>> {
    let mut problems = Vec::new();
    let mut pieces = Vec::new();

    for (index, row) in rows.iter().enumerate() {
        if row.remove {
            continue;
        }
        let label = row.label.trim();
        let number = index + 1;
        let which = if label.is_empty() {
            format!("Shape {number}")
        } else {
            format!("Shape {number} (\"{label}\")")
        };
        let before = problems.len();
        if label.is_empty() {
            problems.push(format!("Shape {number} needs a label."));
        }

        let mut number_box = |text: &str, what: &str| -> u32 {
            match text.trim().parse::<u32>() {
                Ok(n) if n <= MAX_SIZE => n,
                _ => {
                    problems.push(format!(
                        "{which}: {what} must be a whole number from 0 to {MAX_SIZE}."
                    ));
                    0
                }
            }
        };
        let (x, y) = (number_box(&row.x, "X"), number_box(&row.y, "Y"));
        let shape = match row.shape.as_str() {
            "circle" => Some(Shape::Circle {
                cx: x,
                cy: y,
                r: number_box(&row.r, "Radius"),
            }),
            kind @ ("rect" | "rounded_end" | "triangle" | "rounded_rect" | "clipped") => {
                let (w, h) = (number_box(&row.w, "Width"), number_box(&row.h, "Height"));
                match (kind, side_of(&row.side)) {
                    ("rect", _) => Some(Shape::Rect { x, y, w, h }),
                    ("rounded_rect", _) => Some(Shape::RoundedRect {
                        x,
                        y,
                        w,
                        h,
                        r: number_box(&row.r, "Radius"),
                    }),
                    ("clipped", _) => Some(Shape::Clipped {
                        x,
                        y,
                        w,
                        h,
                        cut: number_box(&row.r, "Radius"),
                    }),
                    ("rounded_end", Some(end)) => Some(Shape::RoundedEnd { x, y, w, h, end }),
                    ("triangle", Some(points)) => Some(Shape::Triangle { x, y, w, h, points }),
                    _ => {
                        problems.push(format!("{which}: choose a side."));
                        None
                    }
                }
            }
            _ => {
                problems.push(format!("{which}: choose a shape."));
                None
            }
        };

        let fill = if row.fill == FIXED {
            match Hex::parse(&row.hex) {
                Ok(hex) => Some(Fill::Fixed(hex)),
                Err(e) => {
                    problems.push(format!("{which}: {e}"));
                    None
                }
            }
        } else if let Some(zone) = row.fill.strip_prefix("part:") {
            match template.zone(zone) {
                Some(z) => Some(Fill::Zone(z.name.clone())),
                None => {
                    problems.push(format!(
                        "{which}: the part \"{zone}\" doesn't exist; choose another."
                    ));
                    None
                }
            }
        } else {
            problems.push(format!("{which}: choose its color."));
            None
        };

        // Empty: filled. Otherwise a ring this thick.
        let ring = match row.ring.trim() {
            "" => None,
            text => match text.parse::<u32>() {
                Ok(t) if (1..=MAX_SIZE).contains(&t) => Some(t),
                _ => {
                    problems.push(format!(
                        "{which}: Ring must be empty (a filled shape) or a whole number from 1 to {MAX_SIZE}."
                    ));
                    None
                }
            },
        };

        if let (Some(shape), Some(fill), true) = (shape, fill, problems.len() == before) {
            pieces.push(Piece {
                label: label.to_string(),
                shape,
                fill,
                ring,
            });
        }
    }

    if !problems.is_empty() {
        return Err(problems);
    }
    let mut changed = template.clone();
    changed.pieces = pieces;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn leash() -> Template {
        crate::fixtures::leash() // Strap, Tip, Hardware; 7 hand-drawn shapes
    }

    fn rows(t: &Template) -> Vec<PartRow> {
        PartRow::of(t)
    }

    #[test]
    fn unchanged_rows_change_nothing() {
        let t = leash();
        assert_eq!(apply_parts(&t, &rows(&t), &demo::palettes()), Ok(t));
    }

    #[test]
    fn a_rename_follows_into_the_pieces() {
        let t = leash();
        let mut r = rows(&t);
        r[1].name = "Overlay".into();
        let changed = apply_parts(&t, &r, &demo::palettes()).unwrap();
        assert_eq!(changed.zones[1].name, "Overlay");
        assert_eq!(pieces_using(&changed, "Overlay"), ["Tip overlay"]);
        assert!(pieces_using(&changed, "Tip").is_empty());
        assert_eq!(changed.problems(&demo::palettes()), vec![]);
    }

    #[test]
    fn swapping_two_names_works() {
        // Strap ↔ Tip: each piece must follow its own part, not both flip.
        let t = leash();
        let mut r = rows(&t);
        r[0].name = "Tip".into();
        r[1].name = "Strap".into();
        let changed = apply_parts(&t, &r, &demo::palettes()).unwrap();
        assert_eq!(pieces_using(&changed, "Tip"), ["Strap"]);
        assert_eq!(pieces_using(&changed, "Strap"), ["Tip overlay"]);
    }

    #[test]
    fn adding_a_part_from_the_empty_row() {
        let t = leash();
        let mut r = rows(&t);
        r.push(PartRow {
            name: "Keeper".into(),
            palette: demo::BIOTHANE.into(),
            ..PartRow::default()
        });
        r.push(PartRow::default()); // another empty row: ignored
        let changed = apply_parts(&t, &r, &demo::palettes()).unwrap();
        assert_eq!(changed.zones.len(), 4);
        // No shape uses it yet: allowed (a draft), and the checks say so.
        assert!(
            changed
                .problems(&demo::palettes())
                .contains(&crate::models::TemplateProblem::UnusedZone("Keeper".into()))
        );
    }

    #[test]
    fn a_part_in_use_cant_be_removed_but_an_unused_one_can() {
        let t = leash();
        let mut r = rows(&t);
        r[1].remove = true;
        assert_eq!(
            apply_parts(&t, &r, &demo::palettes()),
            Err(vec![
                "\"Tip\" can't be removed while these use it: Tip overlay. Change or \
                 remove them first."
                    .to_string()
            ])
        );

        let mut t = leash();
        t.pieces.retain(|p| p.label != "Tip overlay");
        let mut r = rows(&t);
        r[1].remove = true;
        let changed = apply_parts(&t, &r, &demo::palettes()).unwrap();
        assert_eq!(changed.zones.len(), 2);
    }

    #[test]
    fn every_problem_is_listed() {
        let t = leash();
        let mut r = rows(&t);
        r[0].name = " ".into();
        r[1].name = "hardware".into(); // clashes with Hardware (case ignored)
        r.push(PartRow {
            original: "Handle".into(),
            name: "Handle".into(),
            ..PartRow::default()
        });
        assert_eq!(
            apply_parts(&t, &r, &demo::palettes()).unwrap_err(),
            vec![
                "The part \"Strap\" needs a name.",
                "There are two parts called \"Hardware\".",
                "The part \"Handle\" was changed elsewhere; reload the page and try again.",
            ]
        );
        // Nothing changed meanwhile.
        assert_eq!(t, leash());
    }

    #[test]
    fn the_palette_must_exist() {
        let t = leash();
        let mut r = rows(&t);
        r[2].palette = "Leather".into();
        assert_eq!(
            apply_parts(&t, &r, &demo::palettes()).unwrap_err(),
            vec!["Choose which palette \"Hardware\" offers."]
        );
    }

    // --- Shapes ---

    #[test]
    fn unchanged_shape_rows_change_nothing() {
        for t in [crate::fixtures::leash(), crate::fixtures::collar()] {
            assert_eq!(
                apply_pieces(&t, &PieceRow::of(&t)),
                Ok(t.clone()),
                "{}",
                t.name
            );
        }
    }

    #[test]
    fn rows_show_every_shape_kind_and_its_color() {
        let t = crate::fixtures::collar(); // triangle, circles, fixed holes
        let r = PieceRow::of(&t);
        let triangle = r.iter().find(|r| r.shape == "triangle").unwrap();
        assert!(triangle.uses("side") && triangle.uses("w") && !triangle.uses("r"));
        assert_eq!(triangle.fill, "part:Strap");
        let hole = r.iter().find(|r| r.label == "Hole 1").unwrap();
        assert!(hole.uses("r") && !hole.uses("w") && !hole.uses("side"));
        assert!(hole.uses("hex"), "a fixed color uses its color box");
        assert!(!triangle.uses("hex"));
        assert_eq!((hole.fill.as_str(), hole.hex.as_str()), (FIXED, "#2b2b2b"));
        // A circle's width and height are its diameter, ready for a switch.
        assert_eq!(hole.w, (hole.r.parse::<u32>().unwrap() * 2).to_string());
    }

    #[test]
    fn editing_adding_and_removing_shapes() {
        let t = leash();
        let mut r = PieceRow::of(&t);
        let count = t.pieces.len();
        r[0].remove = true; // the clip
        r[1].shape = "circle".into(); // the swivel becomes a circle…
        r[1].r = "9".into();
        r[1].fill = part_fill("hardware"); // …colored by Hardware (any case)
        let added = add_row(&t, &mut r);
        r[added].label = "Keeper".into();
        r[added].y = "300".into();

        let changed = apply_pieces(&t, &r).unwrap();
        assert_eq!(changed.pieces.len(), count); // one gone, one added
        assert_eq!(changed.pieces[0].label, "Swivel");
        assert!(matches!(
            changed.pieces[0].shape,
            Shape::Circle { r: 9, .. }
        ));
        assert_eq!(changed.pieces[0].fill, Fill::Zone("Hardware".into()));
        let keeper = changed.pieces.last().unwrap();
        assert_eq!(
            keeper.shape,
            Shape::Rect {
                x: 100, // centred on the 240-wide canvas
                y: 300,
                w: 40,
                h: 40
            }
        );
        assert_eq!(keeper.fill, Fill::Zone("Strap".into())); // the first part
    }

    #[test]
    fn a_new_shape_is_ready_to_save_and_easy_to_see() {
        let t = leash(); // 240 × 640, 7 shapes
        let mut r = PieceRow::of(&t);
        assert_eq!(add_row(&t, &mut r), 7);
        assert_eq!(r[7].label, "Shape 8");
        let changed = apply_pieces(&t, &r).unwrap();
        let new = changed.pieces.last().unwrap();
        // In the middle of the canvas, not hidden in a corner.
        assert_eq!(
            new.shape,
            Shape::Rect {
                x: 100,
                y: 300,
                w: 40,
                h: 40
            }
        );
        assert_eq!(new.fill, Fill::Zone("Strap".into()));

        // A tiny canvas gets a smaller square; no parts → a fixed color.
        let tiny = Template {
            width: 10,
            height: 30,
            zones: vec![],
            pieces: vec![],
            ..t
        };
        let row = PieceRow::new_shape(&tiny, 1);
        assert_eq!(
            (row.x.as_str(), row.y.as_str(), row.w.as_str()),
            ("0", "10", "10")
        );
        assert_eq!(row.fill, FIXED);
    }

    #[test]
    fn a_draft_can_have_shapes_past_the_edge() {
        let t = leash();
        let mut r = PieceRow::of(&t);
        r[0].x = "4999".into();
        let changed = apply_pieces(&t, &r).unwrap();
        assert!(changed.problems(&demo::palettes()).contains(
            &crate::models::TemplateProblem::OutsideCanvas("Clip".into())
        ));
    }

    #[test]
    fn every_shape_mistake_is_listed() {
        let t = leash();
        let mut r = PieceRow::of(&t);
        r[0].x = "-3".into();
        r[0].w = "wide".into();
        r[1].label = " ".into();
        r[2].fill = FIXED.into();
        r[2].hex = "teal".into();
        r[3].fill = part_fill("Handle");
        r[4].shape = "triangle".into();
        r[4].side = "sideways".into();
        r[5].shape = "star".into();
        r[6].remove = true; // removed rows aren't checked
        r[6].x = "?".into();
        assert_eq!(
            apply_pieces(&t, &r).unwrap_err(),
            vec![
                "Shape 1 (\"Clip\"): X must be a whole number from 0 to 5000.",
                "Shape 1 (\"Clip\"): Width must be a whole number from 0 to 5000.",
                "Shape 2 needs a label.",
                "Shape 3 (\"D-ring\"): \"teal\" isn't a color like #1f6f5c.",
                "Shape 4 (\"Strap\"): the part \"Handle\" doesn't exist; choose another.",
                "Shape 5 (\"Tip overlay\"): choose a side.",
                "Shape 6 (\"Top rivet\"): choose a shape.",
            ]
        );
    }

    #[test]
    fn rows_move_up_and_down_but_not_past_the_ends() {
        let t = leash();
        let mut r = PieceRow::of(&t);
        let last = r.len() - 1;
        let labels = |r: &[PieceRow]| r.iter().map(|r| r.label.clone()).collect::<Vec<_>>();

        assert!(move_row(&mut r, "down:0"));
        assert_eq!(labels(&r)[..2], ["Swivel", "Clip"]);
        assert!(move_row(&mut r, "up:1"));
        assert_eq!(labels(&r)[..2], ["Clip", "Swivel"]);

        for request in [
            "up:0",
            &format!("down:{last}"),
            &format!("up:{}", last + 1),
            "up:99",
            "sideways:1",
            "up",
            "up:x",
        ] {
            let before = r.clone();
            assert!(!move_row(&mut r, request), "{request}");
            assert_eq!(r, before);
        }
    }

    #[test]
    fn each_shape_reads_exactly_the_boxes_it_says_it_uses() {
        // The page greys out boxes by `SHAPES[..].uses`; this keeps that list
        // honest. A used box with junk is refused, an unused one is ignored.
        let t = leash();
        for choice in &SHAPES {
            for field in ["x", "y", "w", "h", "r", "side"] {
                let mut row = PieceRow::of(&t).remove(0);
                row.shape = choice.value.into();
                match field {
                    "x" => row.x = "junk".into(),
                    "y" => row.y = "junk".into(),
                    "w" => row.w = "junk".into(),
                    "h" => row.h = "junk".into(),
                    "r" => row.r = "junk".into(),
                    _ => row.side = "junk".into(),
                }
                let refused = apply_pieces(&t, &[row.clone()]).is_err();
                assert_eq!(refused, row.uses(field), "{} {field}", choice.value);
            }
        }
    }

    #[test]
    fn pieces_map_back_to_their_rows() {
        let t = leash();
        let mut r = PieceRow::of(&t);
        r[1].remove = true;
        // Rows 0, 2, 3… make pieces; the removed row doesn't.
        let map = row_of_each_piece(&r);
        assert_eq!(map[..3], [0, 2, 3]);
        assert_eq!(map.len(), apply_pieces(&t, &r).unwrap().pieces.len());
    }

    #[test]
    fn duplicating_a_row_puts_a_moved_copy_after_it() {
        let t = leash();
        let mut r = PieceRow::of(&t);
        let rivet = r.iter().position(|r| r.label == "Top rivet").unwrap();
        assert_eq!(duplicate_row(&mut r, rivet), Some(rivet + 1));
        let (original, copy) = (&r[rivet], &r[rivet + 1]);
        assert_eq!(copy.label, "Top rivet copy");
        assert_eq!(
            copy.x.parse::<u32>().unwrap(),
            original.x.parse::<u32>().unwrap() + 10
        );
        assert_eq!(
            copy.y.parse::<u32>().unwrap(),
            original.y.parse::<u32>().unwrap() + 10
        );
        assert_eq!(
            (copy.shape.as_str(), copy.r.as_str(), copy.fill.as_str()),
            (
                original.shape.as_str(),
                original.r.as_str(),
                original.fill.as_str()
            )
        );
        let changed = apply_pieces(&t, &r).unwrap();
        assert_eq!(changed.pieces.len(), t.pieces.len() + 1);

        // A removed row's copy isn't removed; a missing row copies nothing.
        r[0].remove = true;
        duplicate_row(&mut r, 0);
        assert!(!r[1].remove);
        assert_eq!(duplicate_row(&mut r, 99), None);
    }

    #[test]
    fn renames_reach_the_components_too() {
        // A built two tone leash: the tip overlay colors "Tip".
        let t = demo::templates().remove(1);
        let mut r = rows(&t);
        r[0].name = "Tip".into(); // Strap ↔ Tip, swapped
        r[1].name = "Strap".into();
        let changed = apply_parts(&t, &r, &demo::palettes()).unwrap();
        let build = changed.build.as_ref().unwrap();
        assert_eq!(build.using("Strap"), ["Tip"], "the overlay");
        assert!(build.using("Tip").contains(&"Strap"), "the strap");
        assert_eq!(changed.problems(&demo::palettes()), vec![]);
        // And a part a component uses can't be removed.
        let mut r = rows(&t);
        r[1].remove = true;
        assert_eq!(
            apply_parts(&t, &r, &demo::palettes()).unwrap_err(),
            vec!["\"Tip\" can't be removed while these use it: Tip. Change or remove them first."]
        );
    }
}
