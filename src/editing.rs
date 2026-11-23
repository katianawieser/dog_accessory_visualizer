//! Changing a template's parts (zones) from the editor's form (M4a).
//! Pure: the template and the form's rows in, a new template out.
//!
//! The form shows one row per part (name, palette, a "remove" box) plus an
//! empty row to add one. Each row also carries the part's *original* name in
//! a hidden field. That's how a rename is told apart from "remove Tip, add
//! Toe": the pieces that used "Tip" follow the rename to "Toe".

use crate::models::{Fill, Palette, Template, Zone, find_palette, same_name};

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

/// The labels of the pieces colored by part `zone`.
pub fn pieces_using<'a>(template: &'a Template, zone: &str) -> Vec<&'a str> {
    template
        .pieces
        .iter()
        .filter(|p| matches!(&p.fill, Fill::Zone(z) if same_name(z, zone)))
        .map(|p| p.label.as_str())
        .collect()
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
                    "\"{original}\" can't be removed while these shapes use it: {}. Change or \
                     remove those shapes first.",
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
    for piece in &mut changed.pieces {
        if let Fill::Zone(zone) = &mut piece.fill {
            if let Some((_, new)) = renames.iter().find(|(old, _)| same_name(old, zone)) {
                *zone = new.to_string();
            }
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn leash() -> Template {
        demo::templates().remove(1) // Strap, Tip, Hardware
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
                "\"Tip\" can't be removed while these shapes use it: Tip overlay. Change or \
                 remove those shapes first."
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
}
