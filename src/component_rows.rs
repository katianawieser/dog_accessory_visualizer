//! Changing a built template's components from the editor (M4f). Pure, like
//! `editing`: the template and the form's rows in, a new template (or every
//! problem) out.
//!
//! ## One form for the whole drawing
//!
//! Component rows live in the same form as the custom shapes (the "drawing
//! form"): one Save, one live preview, one "not saved yet" note, one undo
//! history. They sit in their own section of the page and join the form with
//! the HTML `form="shapes-form"` attribute. [`apply_drawing`] reads both.
//!
//! Each row shows only the boxes its kind needs (a keeper has a part, a row
//! of holes a count). Like shape rows, everything is kept exactly as typed,
//! so a form with a mistake comes back without losing anything, and only
//! what can't be saved at all is refused: a component past the strap's end
//! saves as a draft, and the page lists it as a problem.
//!
//! ## The tray
//!
//! "+ Keeper", "+ Nameplate"… append a ready row ([`add_component`]) placed
//! where that kind belongs (a buckle at the strap's start, a keeper halfway
//! along) and colored like its neighbours: strap-like parts take the strap's
//! part, metal takes the part the other hardware uses. The maker can then
//! give it its own part.

use crate::components::{Build, Component, CustomDesign, Half, Material, Placed, Split, StrapEnd};
use crate::editing::{FIXED, MAX_SIZE, PieceRow, apply_pieces, part_fill};
use crate::models::{Fill, Hex, Template, Zone, same_name};

/// A kind of component, as the form names it, with the boxes it uses
/// (space separated, as `data-uses` on the page).
pub struct KindChoice {
    /// Also the database's word, except the quick release's two halves.
    pub key: &'static str,
    pub label: &'static str,
    pub uses: &'static str,
    /// Offered in the tray. The strap isn't: a build has exactly one.
    pub in_tray: bool,
}

const fn kind(key: &'static str, label: &'static str, uses: &'static str) -> KindChoice {
    KindChoice {
        key,
        label,
        uses,
        in_tray: true,
    }
}

/// Every kind, in tray order.
pub const KINDS: [KindChoice; 14] = [
    KindChoice {
        in_tray: false,
        ..kind("strap", "Strap", "length end part split part_b")
    },
    kind("keeper", "Keeper", "part"),
    kind("nameplate", "Nameplate", "part hardware"),
    kind("d_ring", "D-ring", "hardware"),
    kind("rivet", "Rivet", "hardware"),
    kind("hole_row", "Holes", "count"),
    kind("tip_overlay", "Tip overlay", "length part hardware"),
    kind("fi_mount", "Fi mount", "part part_b hardware"),
    kind("classic_buckle", "Classic buckle", "hardware"),
    kind("quick_release_start", "Quick release (start)", "hardware"),
    kind("quick_release_end", "Quick release (end)", "hardware"),
    kind("clip", "Clip", "hardware"),
    kind("handle", "Handle", "part"),
    // The maker's own designs (M4g): the tray lists each design instead
    // (`design:Name`, see [`DESIGN_PREFIX`]).
    KindChoice {
        in_tray: false,
        ..kind("custom", "Your component", "slots")
    },
];

/// A part select's value for a part that doesn't exist yet and is made when
/// the drawing is saved: `new:Fi keeper A` (offering the strap's palette).
/// So a component can get colors of its own without a trip to the parts
/// form: a Fi mount's two keepers, a nameplate.
pub const NEW_PART: &str = "new:";

/// `name` as a new part, unless the template already has a part called
/// that (then that part).
pub fn own_part(template: &Template, name: &str) -> String {
    match template.zone(name) {
        Some(zone) => zone.name.clone(),
        None => format!("{NEW_PART}{name}"),
    }
}

/// The tray's value for one of the maker's designs: `design:Triangle keeper`.
pub const DESIGN_PREFIX: &str = "design:";

/// The strap end choices (also the database's words).
pub const STRAP_ENDS: [(&str, &str); 3] = [
    ("square", "Square"),
    ("rounded", "Rounded"),
    ("pointed", "Pointed"),
];

/// The most holes a row can have.
pub const MAX_HOLES: u32 = 30;

/// The fixed metal color used when a template has no hardware part yet.
const DEFAULT_METAL: &str = "#a8a9ad";

/// One row of the components section, exactly as typed. Boxes the kind
/// doesn't use stay empty and are ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComponentRow {
    /// A key from [`KINDS`]. Fixed for a row: the page sends it hidden.
    pub kind: String,
    pub label: String,
    /// Distance along the strap from its start.
    pub at: String,
    /// A strap's or tip overlay's length.
    pub length: String,
    /// A strap's end: a key from [`STRAP_ENDS`].
    pub end: String,
    /// Where a strap is cut in two; empty for one piece.
    pub split: String,
    /// The (first) strap-like part: a part's name.
    pub part: String,
    /// The second one: a split strap's second piece, a Fi mount's keeper B.
    pub part_b: String,
    /// `part:<zone>` or [`FIXED`].
    pub hardware: String,
    /// The fixed metal color, used when `hardware` is [`FIXED`].
    pub hex: String,
    /// How many holes.
    pub count: String,
    /// One of the maker's designs (kind "custom"): its name.
    pub design: String,
    /// For a design, the part chosen for each of its color slots:
    /// (slot, part), in the design's slot order.
    pub slots: Vec<(String, String)>,
    pub remove: bool,
}

impl ComponentRow {
    /// The rows that show a build's components as they are.
    pub fn of(build: &Build) -> Vec<ComponentRow> {
        build
            .components
            .iter()
            .map(ComponentRow::from_placed)
            .collect()
    }

    fn from_placed(placed: &Placed) -> ComponentRow {
        let mut row = ComponentRow {
            label: placed.label.clone(),
            at: placed.at.to_string(),
            hex: DEFAULT_METAL.into(),
            ..ComponentRow::default()
        };
        let metal = |row: &mut ComponentRow, fill: &Fill| match fill {
            Fill::Zone(zone) => row.hardware = part_fill(zone),
            Fill::Fixed(hex) => (row.hardware, row.hex) = (FIXED.into(), hex.to_string()),
        };
        row.kind = match &placed.component {
            Component::Strap {
                length,
                end,
                part,
                split,
            } => {
                row.length = length.to_string();
                row.end = end_key(*end).into();
                row.part = part.clone();
                if let Some(split) = split {
                    row.split = split.at.to_string();
                    row.part_b = split.part.clone();
                }
                "strap"
            }
            Component::ClassicBuckle { hardware } => {
                metal(&mut row, hardware);
                "classic_buckle"
            }
            Component::QuickRelease { half, hardware } => {
                metal(&mut row, hardware);
                match half {
                    Half::Start => "quick_release_start",
                    Half::End => "quick_release_end",
                }
            }
            Component::DRing { hardware } => {
                metal(&mut row, hardware);
                "d_ring"
            }
            Component::Keeper { part } => {
                row.part = part.clone();
                "keeper"
            }
            Component::Nameplate { part, hardware } => {
                row.part = part.clone();
                metal(&mut row, hardware);
                "nameplate"
            }
            Component::TipOverlay {
                length,
                part,
                hardware,
            } => {
                row.length = length.to_string();
                row.part = part.clone();
                metal(&mut row, hardware);
                "tip_overlay"
            }
            Component::FiMount {
                keeper_a,
                keeper_b,
                hardware,
            } => {
                row.part = keeper_a.clone();
                row.part_b = keeper_b.clone();
                metal(&mut row, hardware);
                "fi_mount"
            }
            Component::Rivet { hardware } => {
                metal(&mut row, hardware);
                "rivet"
            }
            Component::HoleRow { count } => {
                row.count = count.to_string();
                "hole_row"
            }
            Component::Clip { hardware } => {
                metal(&mut row, hardware);
                "clip"
            }
            Component::Handle { part } => {
                row.part = part.clone();
                "handle"
            }
            Component::Custom { design, slots } => {
                row.design = design.name.clone();
                row.slots = slot_rows(design, slots);
                "custom"
            }
        }
        .into();
        row
    }

    /// The row's kind, if it's a known one.
    pub fn kind(&self) -> Option<&'static KindChoice> {
        KINDS.iter().find(|k| k.key == self.kind)
    }

    /// Whether this row's kind (and hardware choice) uses `field`, per
    /// [`KINDS`]; a fixed metal also uses "hex".
    pub fn uses(&self, field: &str) -> bool {
        let kind = self.kind().map(|k| k.uses).unwrap_or("");
        let uses_kind = kind.split_whitespace().any(|f| f == field);
        match field {
            "hex" => kind.contains("hardware") && self.hardware == FIXED,
            _ => uses_kind,
        }
    }
}

/// The design's slots, each with its chosen part (empty if none).
fn slot_rows(design: &CustomDesign, chosen: &[(String, String)]) -> Vec<(String, String)> {
    design
        .slots()
        .map(|slot| {
            let part = chosen
                .iter()
                .find(|(s, _)| same_name(s, &slot.name))
                .map(|(_, p)| p.clone())
                .unwrap_or_default();
            (slot.name.clone(), part)
        })
        .collect()
}

fn end_key(end: StrapEnd) -> &'static str {
    match end {
        StrapEnd::Square => "square",
        StrapEnd::Rounded => "rounded",
        StrapEnd::Pointed => "pointed",
    }
}

fn end_of(key: &str) -> Option<StrapEnd> {
    Some(match key {
        "square" => StrapEnd::Square,
        "rounded" => StrapEnd::Rounded,
        "pointed" => StrapEnd::Pointed,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// The tray
// ---------------------------------------------------------------------------

/// Append a new component of `kind` (a key from [`KINDS`], not the strap,
/// or `design:Name` for one of `designs`); returns its row index, or None
/// for an unknown kind or a template that isn't built from components.
pub fn add_component(
    template: &Template,
    rows: &mut Vec<ComponentRow>,
    kind: &str,
    designs: &[CustomDesign],
) -> Option<usize> {
    let row = match kind.strip_prefix(DESIGN_PREFIX) {
        Some(name) => {
            let design = designs.iter().find(|d| same_name(&d.name, name))?;
            new_custom(template, rows, design)?
        }
        None => new_component(template, rows, kind)?,
    };
    rows.push(row);
    Some(rows.len() - 1)
}

/// A new row of `kind`, placed where that kind belongs on the strap as the
/// rows describe it, and colored like the rest of the build.
fn new_component(template: &Template, rows: &[ComponentRow], kind: &str) -> Option<ComponentRow> {
    let choice = KINDS.iter().find(|k| k.key == kind && k.in_tray)?;
    let build = template.build.as_ref()?;

    // The strap as the form has it (it may be unsaved), else as saved.
    let strap = rows.iter().find(|r| r.kind == "strap" && !r.remove);
    let saved_strap = build.components.iter().find_map(|p| match &p.component {
        Component::Strap { length, part, .. } => Some((*length, part.clone())),
        _ => None,
    });
    let length = strap
        .and_then(|r| r.length.trim().parse::<u32>().ok())
        .or(saved_strap.as_ref().map(|(l, _)| *l))
        .unwrap_or(300);
    let strap_part = strap
        .map(|r| r.part.clone())
        .filter(|p| !p.trim().is_empty())
        .or(saved_strap.map(|(_, p)| p))
        .or(template.zones.first().map(|z| z.name.clone()))
        .unwrap_or_default();
    // The second piece of a split strap (the tail), for a Fi mount's keeper B.
    let tail_part = strap
        .filter(|r| !r.split.trim().is_empty() && !r.part_b.trim().is_empty())
        .map_or_else(|| strap_part.clone(), |r| r.part_b.clone());
    let (hardware, hex) = default_hardware(template, build);

    let at = match kind {
        "classic_buckle" | "quick_release_start" | "clip" => 0,
        "quick_release_end" | "handle" => length,
        _ => length / 2,
    };
    // A Fi mount's two keepers are colored on their own (Katiana): each
    // gets its own part, made on save if the template doesn't have it yet.
    let (strap_part, tail_part) = if kind == "fi_mount" {
        (
            own_part(template, "Fi keeper A"),
            own_part(template, "Fi keeper B"),
        )
    } else {
        (strap_part, tail_part)
    };
    let uses = |field: &str| choice.uses.split_whitespace().any(|f| f == field);
    Some(ComponentRow {
        kind: kind.into(),
        label: unique_label(rows, choice.label),
        at: at.to_string(),
        length: if uses("length") {
            "90".into()
        } else {
            String::new()
        },
        part: if uses("part") {
            strap_part
        } else {
            String::new()
        },
        part_b: if uses("part_b") {
            tail_part
        } else {
            String::new()
        },
        hardware: if uses("hardware") {
            hardware
        } else {
            String::new()
        },
        hex,
        count: if uses("count") {
            "5".into()
        } else {
            String::new()
        },
        ..ComponentRow::default()
    })
}

/// A new row for one of the maker's designs, halfway along the strap. Each
/// slot gets the template's part of the same name if there is one, else
/// the strap's part if that offers the slot's palette, else the first part
/// that does, else the strap's part.
fn new_custom(
    template: &Template,
    rows: &[ComponentRow],
    design: &CustomDesign,
) -> Option<ComponentRow> {
    let strap = new_component(template, rows, "keeper")?; // its place and part
    let strap_part = template.zone(&strap.part);
    let slots = design
        .slots()
        .map(|slot| {
            let part = template
                .zone(&slot.name)
                .or(strap_part.filter(|z| same_name(&z.palette, &slot.palette)))
                .or_else(|| {
                    template
                        .zones
                        .iter()
                        .find(|z| same_name(&z.palette, &slot.palette))
                })
                .or(strap_part)
                .map(|z| z.name.clone())
                .unwrap_or_default();
            (slot.name.clone(), part)
        })
        .collect();
    Some(ComponentRow {
        kind: "custom".into(),
        label: unique_label(rows, &design.name),
        at: strap.at,
        design: design.name.clone(),
        slots,
        hex: DEFAULT_METAL.into(),
        ..ComponentRow::default()
    })
}

/// The hardware a new component uses: the part the build's other metal
/// uses (else a part named like "Hardware"), else a fixed metal grey.
fn default_hardware(template: &Template, build: &Build) -> (String, String) {
    let metal_part = build
        .parts()
        .into_iter()
        .find(|(_, material)| *material == Material::Hardware)
        .map(|(name, _)| name)
        .or_else(|| {
            template
                .zones
                .iter()
                .find(|z| {
                    let n = z.name.to_lowercase();
                    n.contains("hardware") || n.contains("metal")
                })
                .map(|z| z.name.clone())
        });
    match metal_part {
        Some(part) => (part_fill(&part), DEFAULT_METAL.into()),
        None => (FIXED.into(), DEFAULT_METAL.into()),
    }
}

/// `base`, or "base 2", "base 3"… whichever no row has yet.
fn unique_label(rows: &[ComponentRow], base: &str) -> String {
    let taken = |label: &str| rows.iter().any(|r| same_name(&r.label, label));
    if !taken(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|label| !taken(label))
        .expect("some number is free")
}

// ---------------------------------------------------------------------------
// Applying the form
// ---------------------------------------------------------------------------

/// The template with its components as the form says, or every problem in
/// the maker's words. Rows are numbered from 1 in messages, as on the page.
pub fn apply_components(
    template: &Template,
    rows: &[ComponentRow],
    designs: &[CustomDesign],
) -> Result<Template, Vec<String>> {
    let Some(build) = &template.build else {
        return if rows.is_empty() {
            Ok(template.clone())
        } else {
            Err(vec!["This template isn't built from components.".into()])
        };
    };
    let mut problems = Vec::new();
    let mut components = Vec::new();
    // Parts chosen as "new part" (`new:Name`): made with the strap's palette.
    let mut added: Vec<Zone> = Vec::new();
    let new_palette = rows
        .iter()
        .find(|r| r.kind == "strap")
        .and_then(|r| template.zone(&r.part))
        .or(template.zones.first())
        .map(|z| z.palette.clone())
        .unwrap_or_default();

    for (index, row) in rows.iter().enumerate() {
        let number = index + 1;
        let label = row.label.trim();
        let which = if label.is_empty() {
            format!("Component {number}")
        } else {
            format!("Component {number} (\"{label}\")")
        };
        if row.remove {
            if row.kind == "strap" {
                problems.push(format!("{which}: the strap can't be removed."));
            }
            continue;
        }
        let before = problems.len();
        if label.is_empty() {
            problems.push(format!("Component {number} needs a name."));
        }

        let mut number_box = |text: &str, what: &str, low: u32, high: u32| -> u32 {
            match text.trim().parse::<u32>() {
                Ok(n) if (low..=high).contains(&n) => n,
                _ => {
                    problems.push(format!(
                        "{which}: {what} must be a whole number from {low} to {high}."
                    ));
                    low
                }
            }
        };
        let at = number_box(&row.at, "“Along the strap”", 0, MAX_SIZE);
        let uses = |field: &str| row.uses(field);
        let length = uses("length").then(|| number_box(&row.length, "Length", 1, MAX_SIZE));
        let count = uses("count").then(|| number_box(&row.count, "Holes", 1, MAX_HOLES));
        let split = (uses("split") && !row.split.trim().is_empty())
            .then(|| number_box(&row.split, "“Split at”", 0, MAX_SIZE));

        let mut part = |name: &str, what: &str| -> String {
            if let Some(new) = name.trim().strip_prefix(NEW_PART) {
                let new = new.trim();
                if new.is_empty() {
                    problems.push(format!("{which}: give the new part a name."));
                    return String::new();
                }
                if let Some(zone) = template.zone(new) {
                    return zone.name.clone();
                }
                if let Some(zone) = added.iter().find(|z| same_name(&z.name, new)) {
                    return zone.name.clone();
                }
                added.push(Zone::new(new, &new_palette));
                return new.to_string();
            }
            match template.zone(name) {
                Some(zone) => zone.name.clone(),
                None if name.trim().is_empty() => {
                    problems.push(format!("{which}: choose its {what}."));
                    String::new()
                }
                None => {
                    problems.push(format!(
                        "{which}: the part \"{}\" doesn't exist; choose another.",
                        name.trim()
                    ));
                    String::new()
                }
            }
        };
        let part_a = uses("part").then(|| part(&row.part, "part"));
        let part_b = (uses("part_b") && (row.kind != "strap" || split.is_some()))
            .then(|| part(&row.part_b, "second part"));
        // One of the maker's designs, with the part chosen for each slot.
        let custom = if uses("slots") {
            designs
                .iter()
                .find(|d| same_name(&d.name, &row.design))
                .map(|design| {
                    let slots: Vec<(String, String)> = slot_rows(design, &row.slots)
                        .into_iter()
                        .map(|(slot, name)| {
                            let what = format!("part for \"{slot}\"");
                            let filled = part(&name, &what);
                            (slot, filled)
                        })
                        .collect();
                    (design, slots)
                })
        } else {
            None
        };
        let hardware = if !uses("hardware") {
            None
        } else if row.hardware == FIXED {
            match Hex::parse(&row.hex) {
                Ok(hex) => Some(Fill::Fixed(hex)),
                Err(e) => {
                    problems.push(format!("{which}: {e}"));
                    None
                }
            }
        } else {
            let zone = row.hardware.strip_prefix("part:").unwrap_or("");
            Some(Fill::Zone(part(zone, "hardware")))
        };

        let end = if row.kind == "strap" {
            let end = end_of(&row.end);
            if end.is_none() {
                problems.push(format!("{which}: choose the strap's end."));
            }
            end
        } else {
            None
        };

        // Every box was read above; a missing one only happens with a
        // problem already listed, so these defaults are never saved.
        let a = || part_a.clone().unwrap_or_default();
        let b = || part_b.clone().unwrap_or_default();
        let metal = || hardware.clone().unwrap_or(Fill::Zone(String::new()));
        let component = match row.kind.as_str() {
            "strap" => Some(Component::Strap {
                length: length.unwrap_or(1),
                end: end.unwrap_or(StrapEnd::Square),
                part: a(),
                split: split.map(|at| Split { at, part: b() }),
            }),
            "keeper" => Some(Component::Keeper { part: a() }),
            "handle" => Some(Component::Handle { part: a() }),
            "nameplate" => Some(Component::Nameplate {
                part: a(),
                hardware: metal(),
            }),
            "tip_overlay" => Some(Component::TipOverlay {
                length: length.unwrap_or(1),
                part: a(),
                hardware: metal(),
            }),
            "fi_mount" => Some(Component::FiMount {
                keeper_a: a(),
                keeper_b: b(),
                hardware: metal(),
            }),
            "d_ring" => Some(Component::DRing { hardware: metal() }),
            "rivet" => Some(Component::Rivet { hardware: metal() }),
            "clip" => Some(Component::Clip { hardware: metal() }),
            "classic_buckle" => Some(Component::ClassicBuckle { hardware: metal() }),
            "quick_release_start" | "quick_release_end" => Some(Component::QuickRelease {
                half: if row.kind == "quick_release_start" {
                    Half::Start
                } else {
                    Half::End
                },
                hardware: metal(),
            }),
            "hole_row" => Some(Component::HoleRow {
                count: count.unwrap_or(1),
            }),
            "custom" => match custom {
                Some((design, slots)) => Some(Component::Custom {
                    design: design.clone(),
                    slots,
                }),
                None => {
                    problems.push(format!(
                        "{which}: the component \"{}\" no longer exists; remove this row.",
                        row.design.trim()
                    ));
                    None
                }
            },
            _ => {
                problems.push(format!("{which}: unknown kind of component."));
                None
            }
        };
        if let (Some(component), true) = (component, problems.len() == before) {
            components.push(Placed::new(label, at, component));
        }
    }

    if !problems.is_empty() {
        return Err(problems);
    }
    if !components
        .iter()
        .any(|p| matches!(p.component, Component::Strap { .. }))
    {
        return Err(vec!["A built template needs its strap.".into()]);
    }
    let mut changed = template.clone();
    changed.zones.extend(added);
    changed.build = Some(Build {
        components,
        ..build.clone()
    });
    Ok(changed)
}

/// The whole drawing form: the components (when the form has them; `None`
/// leaves the saved ones as they are), then the custom shapes. Every
/// problem from both, components first, as on the page.
pub fn apply_drawing(
    template: &Template,
    components: Option<&[ComponentRow]>,
    pieces: &[PieceRow],
    designs: &[CustomDesign],
) -> Result<Template, Vec<String>> {
    let built = match components {
        Some(rows) => apply_components(template, rows, designs),
        None => Ok(template.clone()),
    };
    // Check the shapes either way, so every problem is listed at once.
    let base = built.as_ref().unwrap_or(template);
    match (built.as_ref(), apply_pieces(base, pieces)) {
        (Ok(_), Ok(done)) => Ok(done),
        (built, shaped) => {
            let mut problems = built.err().cloned().unwrap_or_default();
            problems.extend(shaped.err().unwrap_or_default());
            Err(problems)
        }
    }
}

/// For each component `apply_components` makes from `rows`, the row it
/// came from (removed rows make none), for the editor's
/// click-a-component-to-find-its-row and drag.
pub fn row_of_each_component(rows: &[ComponentRow]) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, r)| !r.remove)
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{StrapWidth, fi_classic_collar};
    use crate::demo;

    fn fi() -> Template {
        fi_classic_collar(StrapWidth::W5_8).template("Fi", "Biothane", "Hardware finish")
    }

    fn row<'a>(rows: &'a mut [ComponentRow], label: &str) -> &'a mut ComponentRow {
        rows.iter_mut()
            .find(|r| r.label == label)
            .expect("row exists")
    }

    #[test]
    fn rows_show_a_build_and_save_it_back_unchanged() {
        for template in demo::templates() {
            let build = template.build.as_ref().expect("examples are built");
            let rows = ComponentRow::of(build);
            assert_eq!(rows.len(), build.components.len());
            assert_eq!(
                apply_components(&template, &rows, &[]),
                Ok(template.clone()),
                "{}",
                template.name
            );
        }
    }

    #[test]
    fn every_kind_reads_exactly_the_boxes_it_uses() {
        // Each kind's `uses` lists a box exactly when the rows fill it in.
        let mut all = Vec::new();
        for template in demo::templates() {
            all.extend(ComponentRow::of(template.build.as_ref().unwrap()));
        }
        for row in &all {
            for (field, value) in [
                ("length", &row.length),
                ("count", &row.count),
                ("part", &row.part),
                ("hardware", &row.hardware),
            ] {
                assert_eq!(row.uses(field), !value.is_empty(), "{} {field}", row.kind);
            }
        }
        // Every built-in kind appears in the examples.
        for kind in KINDS.iter().filter(|k| k.key != "custom") {
            assert!(all.iter().any(|r| r.kind == kind.key), "{}", kind.key);
        }
    }

    #[test]
    fn moving_and_recoloring_a_component() {
        let template = fi();
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        row(&mut rows, "Nameplate").at = "150".into();
        row(&mut rows, "Nameplate").part = "fi keeper a".into(); // any case
        let changed = apply_components(&template, &rows, &[]).unwrap();
        let plate = &changed.build.as_ref().unwrap().components[4];
        assert_eq!(plate.at, 150);
        assert_eq!(
            plate.component,
            Component::Nameplate {
                part: "Fi keeper A".into(),
                hardware: Fill::Zone("Hardware".into())
            }
        );
        // Nothing else changed.
        assert_eq!(changed.zones, template.zones);
        assert_eq!(changed.pieces, template.pieces);
    }

    #[test]
    fn removing_a_component_but_never_the_strap() {
        let template = fi();
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        row(&mut rows, "Holes").remove = true;
        let changed = apply_components(&template, &rows, &[]).unwrap();
        let build = changed.build.as_ref().unwrap();
        assert!(build.components.iter().all(|p| p.label != "Holes"));

        row(&mut rows, "Strap").remove = true;
        let problems = apply_components(&template, &rows, &[]).unwrap_err();
        assert_eq!(
            problems,
            vec!["Component 1 (\"Strap\"): the strap can't be removed."]
        );
    }

    #[test]
    fn mistakes_are_all_listed_in_the_makers_words() {
        let template = fi();
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        row(&mut rows, "Nameplate").at = "abc".into();
        row(&mut rows, "Nameplate").hardware = "part:Gold".into();
        row(&mut rows, "Holes").count = "0".into();
        row(&mut rows, "Buckle").label = " ".into();
        row(&mut rows, "Strap").split = String::new(); // one piece now: fine
        let problems = apply_components(&template, &rows, &[]).unwrap_err();
        assert_eq!(
            problems,
            vec![
                "Component 2 needs a name.",
                "Component 5 (\"Nameplate\"): “Along the strap” must be a whole number from 0 to 5000.",
                "Component 5 (\"Nameplate\"): the part \"Gold\" doesn't exist; choose another.",
                "Component 7 (\"Holes\"): Holes must be a whole number from 1 to 30.",
            ]
        );
    }

    #[test]
    fn a_split_strap_needs_its_second_part() {
        let template = fi();
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        row(&mut rows, "Strap").part_b = String::new();
        assert_eq!(
            apply_components(&template, &rows, &[]).unwrap_err(),
            vec!["Component 1 (\"Strap\"): choose its second part."]
        );
        // Without a split, the second part isn't needed.
        row(&mut rows, "Strap").split = String::new();
        let changed = apply_components(&template, &rows, &[]).unwrap();
        let strap = &changed.build.as_ref().unwrap().components[0].component;
        assert!(matches!(strap, Component::Strap { split: None, .. }));
    }

    #[test]
    fn fixed_metal_is_a_color() {
        let template = fi();
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        row(&mut rows, "D-ring").hardware = FIXED.into();
        row(&mut rows, "D-ring").hex = "#000000".into();
        assert!(row(&mut rows, "D-ring").uses("hex"));
        let changed = apply_components(&template, &rows, &[]).unwrap();
        let ring = &changed.build.as_ref().unwrap().components[3].component;
        assert_eq!(
            *ring,
            Component::DRing {
                hardware: Fill::Fixed(Hex::parse("#000000").unwrap())
            }
        );
    }

    #[test]
    fn the_tray_adds_ready_components_colored_like_the_build() {
        let template = fi();
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        let n = rows.len();

        assert_eq!(add_component(&template, &mut rows, "keeper", &[]), Some(n));
        let keeper = &rows[n];
        // "Keeper" is free on this collar (its keeper is the "Strapkeeper").
        assert_eq!(
            (keeper.label.as_str(), keeper.at.as_str()),
            ("Keeper", "220")
        );
        assert_eq!(keeper.part, "Strap A", "the strap's own part");

        add_component(&template, &mut rows, "keeper", &[]);
        assert_eq!(rows[n + 1].label, "Keeper 2");

        add_component(&template, &mut rows, "nameplate", &[]);
        assert_eq!(rows[n + 2].hardware, "part:Hardware");
        add_component(&template, &mut rows, "fi_mount", &[]);
        // Its keepers have parts of their own (this collar has them already).
        assert_eq!(
            (rows[n + 3].part.as_str(), rows[n + 3].part_b.as_str()),
            ("Fi keeper A", "Fi keeper B")
        );
        add_component(&template, &mut rows, "handle", &[]);
        assert_eq!(rows[n + 4].at, "440", "a handle goes at the strap's end");

        // Everything added saves and draws.
        let changed = apply_components(&template, &rows, &[]).unwrap();
        assert_eq!(changed.build.as_ref().unwrap().components.len(), n + 5);

        // Not the strap, not nonsense, not a template without components.
        assert_eq!(add_component(&template, &mut rows, "strap", &[]), None);
        assert_eq!(add_component(&template, &mut rows, "teapot", &[]), None);
        let blank = crate::fixtures::leash();
        assert_eq!(add_component(&blank, &mut Vec::new(), "keeper", &[]), None);
    }

    #[test]
    fn the_tray_follows_the_unsaved_strap() {
        let template = fi();
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        row(&mut rows, "Strap").length = "200".into();
        add_component(&template, &mut rows, "rivet", &[]);
        assert_eq!(rows.last().unwrap().at, "100");
    }

    #[test]
    fn without_a_hardware_part_new_metal_is_a_fixed_grey() {
        let mut template = fi();
        // Make every hardware a fixed color and drop the part.
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        for r in rows.iter_mut().filter(|r| !r.hardware.is_empty()) {
            r.hardware = FIXED.into();
        }
        template = apply_components(&template, &rows, &[]).unwrap();
        template.zones.retain(|z| z.name != "Hardware");
        add_component(&template, &mut rows, "rivet", &[]);
        let rivet = rows.last().unwrap();
        assert_eq!(
            (rivet.hardware.as_str(), rivet.hex.as_str()),
            (FIXED, DEFAULT_METAL)
        );
    }

    #[test]
    fn the_drawing_form_lists_problems_from_both_sections() {
        let template = fi();
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        row(&mut rows, "Strapkeeper").part = "Nope".into();
        let mut shape = PieceRow::new_shape(&template, 1);
        shape.label = String::new();
        let problems = apply_drawing(&template, Some(&rows), &[shape.clone()], &[]).unwrap_err();
        assert_eq!(problems.len(), 2);
        assert!(problems[0].starts_with("Component 3"));
        assert_eq!(problems[1], "Shape 1 needs a label.");

        // No component rows in the form: components untouched.
        shape.label = "Dot".into();
        let done = apply_drawing(&template, None, &[shape], &[]).unwrap();
        assert_eq!(done.build, template.build);
        assert_eq!(done.pieces.len(), 1);
    }

    #[test]
    fn the_makers_own_components_join_from_the_tray_with_their_slots_filled() {
        let template = fi();
        let designs = [crate::fixtures::triangle_design()];
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        let n = rows.len();
        let added = add_component(&template, &mut rows, "design:triangle KEEPER", &designs);
        assert_eq!(added, Some(n));
        let row = &rows[n];
        assert_eq!(
            (row.kind.as_str(), row.design.as_str()),
            ("custom", "Triangle keeper")
        );
        assert_eq!(row.label, "Triangle keeper");
        // Slot "Main" offers Biothane: the strap's part offers it too.
        assert_eq!(row.slots, vec![("Main".to_string(), "Strap A".to_string())]);
        assert!(row.uses("slots") && !row.uses("part"));

        // It saves, draws, and shows again as the same row.
        let changed = apply_components(&template, &rows, &designs).unwrap();
        let build = changed.build.as_ref().unwrap();
        assert_eq!(ComponentRow::of(build)[n], rows[n]);
        assert!(
            build
                .pieces()
                .iter()
                .any(|p| p.label == "Triangle keeper · Point")
        );
        assert_eq!(build.using("Strap A").last(), Some(&"Triangle keeper"));

        // A slot can be filled by another part; an unknown one is refused.
        rows[n].slots[0].1 = "Nameplate".into();
        assert!(apply_components(&template, &rows, &designs).is_ok());
        rows[n].slots[0].1 = "Nope".into();
        assert_eq!(
            apply_components(&template, &rows, &designs).unwrap_err(),
            vec![
                "Component 8 (\"Triangle keeper\"): the part \"Nope\" doesn't exist; choose another."
            ]
        );
        // A design that's gone is explained.
        rows[n].slots[0].1 = "Strap A".into();
        assert_eq!(
            apply_components(&template, &rows, &[]).unwrap_err(),
            vec![
                "Component 8 (\"Triangle keeper\"): the component \"Triangle keeper\" no longer exists; remove this row."
            ]
        );
        assert_eq!(
            add_component(&template, &mut rows, "design:Nope", &designs),
            None
        );
    }

    #[test]
    fn a_new_part_is_made_when_a_component_asks_for_one() {
        // A collar without Fi keeper parts: the tray's Fi mount asks for them.
        let template = crate::components::classic_collar(StrapWidth::W1, true).template(
            "Collar",
            "Biothane",
            "Hardware finish",
        );
        let mut rows = ComponentRow::of(template.build.as_ref().unwrap());
        let n = add_component(&template, &mut rows, "fi_mount", &[]).unwrap();
        assert_eq!(
            (rows[n].part.as_str(), rows[n].part_b.as_str()),
            ("new:Fi keeper A", "new:Fi keeper B")
        );
        let changed = apply_components(&template, &rows, &[]).unwrap();
        let added: Vec<_> = changed.zones[template.zones.len()..]
            .iter()
            .map(|z| (z.name.as_str(), z.palette.as_str()))
            .collect();
        assert_eq!(
            added,
            [("Fi keeper A", "Biothane"), ("Fi keeper B", "Biothane")]
        );
        assert!(changed.problems(&demo::palettes()).is_empty());

        // Asked twice, made once; an existing part (any case) is reused.
        let n2 = add_component(&template, &mut rows, "keeper", &[]).unwrap();
        rows[n2].part = "new: fi KEEPER a".into();
        let twice = apply_components(&template, &rows, &[]).unwrap();
        assert_eq!(twice.zones.len(), template.zones.len() + 2);
        rows[n2].part = "new:tip".into();
        let reused = apply_components(&template, &rows, &[]).unwrap();
        assert_eq!(reused.zones.len(), template.zones.len() + 2);

        // A new part needs a name.
        rows[n2].part = "new: ".into();
        assert_eq!(
            apply_components(&template, &rows, &[]).unwrap_err(),
            vec![format!(
                "Component {} (\"Keeper 2\"): give the new part a name.",
                n2 + 1
            )]
        );
    }
}
