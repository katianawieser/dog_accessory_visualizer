//! Reading HTML forms, kept free of web code so it can be unit tested.
//!
//! A browser sends a form as `name=value` pairs. Axum's `Form` extractor can
//! hand us those pairs as a plain list, and [`FormData`] reads from it (the
//! same helper as Munchiko Calendar's).

use crate::component_rows::ComponentRow;
pub use crate::editing::MAX_SIZE;
use crate::editing::{PartRow, PieceRow};
use crate::models::{Availability, Hex, Swatch};

/// The fields of one form submission.
#[derive(Debug, Clone, Default)]
pub struct FormData(Vec<(String, String)>);

impl FormData {
    pub fn new(pairs: Vec<(String, String)>) -> Self {
        Self(pairs)
    }

    /// The field's value with surrounding spaces trimmed; empty if missing.
    pub fn text(&self, name: &str) -> String {
        self.0
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.trim().to_string())
            .unwrap_or_default()
    }

    /// A checkbox: browsers only send it when it's ticked.
    pub fn checked(&self, name: &str) -> bool {
        self.0.iter().any(|(key, _)| key == name)
    }

    /// The parts form's rows. Each row's fields are numbered
    /// (`part_name_0`, `part_palette_0`, `part_original_0`, `part_remove_0`)
    /// rather than repeated, because an unticked checkbox sends nothing, so
    /// repeated `part_remove` values couldn't be matched to their rows.
    pub fn part_rows(&self) -> Vec<PartRow> {
        let count: usize = self.text("part_count").parse().unwrap_or(0);
        (0..count.min(MAX_ROWS))
            .map(|i| PartRow {
                original: self.text(&format!("part_original_{i}")),
                name: self.text(&format!("part_name_{i}")),
                palette: self.text(&format!("part_palette_{i}")),
                remove: self.checked(&format!("part_remove_{i}")),
            })
            .collect()
    }

    /// The shapes form's rows, numbered the same way (`piece_label_0`, …,
    /// `piece_count`).
    pub fn piece_rows(&self) -> Vec<PieceRow> {
        let count: usize = self.text("piece_count").parse().unwrap_or(0);
        (0..count.min(MAX_ROWS))
            .map(|i| {
                let field = |name: &str| self.text(&format!("piece_{name}_{i}"));
                PieceRow {
                    label: field("label"),
                    shape: field("shape"),
                    x: field("x"),
                    y: field("y"),
                    w: field("w"),
                    h: field("h"),
                    r: field("r"),
                    side: field("side"),
                    fill: field("fill"),
                    hex: field("hex"),
                    ring: field("ring"),
                    remove: self.checked(&format!("piece_remove_{i}")),
                }
            })
            .collect()
    }
    /// The components section of the drawing form (M4f): `comp_{field}_{i}`
    /// and `comp_rows`. None when the form has no components section (a
    /// template that isn't built), which leaves the components alone.
    pub fn component_rows(&self) -> Option<Vec<ComponentRow>> {
        if !self.0.iter().any(|(key, _)| key == "comp_rows") {
            return None;
        }
        let count: usize = self.text("comp_rows").parse().unwrap_or(0);
        let rows = (0..count.min(MAX_ROWS))
            .map(|i| {
                let field = |name: &str| self.text(&format!("comp_{name}_{i}"));
                ComponentRow {
                    kind: field("kind"),
                    label: field("label"),
                    at: field("at"),
                    length: field("length"),
                    end: field("end"),
                    split: field("split"),
                    part: field("part"),
                    part_b: field("part_b"),
                    hardware: field("hardware"),
                    hex: field("hex"),
                    count: field("count"),
                    design: field("design"),
                    // A design's color slots: `comp_slot_{i}_{j}` (the slot's
                    // name, hidden) and `comp_slotpart_{i}_{j}` (the part).
                    slots: (0..self
                        .text(&format!("comp_slots_{i}"))
                        .parse()
                        .unwrap_or(0usize)
                        .min(MAX_ROWS))
                        .map(|j| {
                            (
                                self.text(&format!("comp_slot_{i}_{j}")),
                                self.text(&format!("comp_slotpart_{i}_{j}")),
                            )
                        })
                        .collect(),
                    remove: self.checked(&format!("comp_remove_{i}")),
                }
            })
            .collect();
        Some(rows)
    }
}

/// More rows than any real form has: a guard against a crafted
/// `part_count=99999999`.
const MAX_ROWS: usize = 500;

/// One option in a `<select>` whose choices come from the database.
pub struct OptionView {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

impl OptionView {
    /// Options with the same value and label, `selected` chosen ignoring case.
    pub fn list<'a>(names: impl IntoIterator<Item = &'a str>, selected: &str) -> Vec<OptionView> {
        names
            .into_iter()
            .map(|name| OptionView {
                value: name.to_string(),
                label: name.to_string(),
                selected: name.eq_ignore_ascii_case(selected.trim()),
            })
            .collect()
    }
}

/// A canvas width or height from a number box.
pub fn size(text: &str, what: &str) -> Result<u32, String> {
    match text.trim().parse::<u32>() {
        Ok(n) if (1..=MAX_SIZE).contains(&n) => Ok(n),
        _ => Err(format!(
            "The {what} must be a whole number from 1 to {MAX_SIZE}."
        )),
    }
}

/// One option in a `<select>`.
pub struct Choice {
    pub value: &'static str,
    pub label: &'static str,
    pub selected: bool,
}

/// The form values for availability, with what the maker reads.
const AVAILABILITY: [(Availability, &str, &str); 3] = [
    (Availability::Available, "available", "Available"),
    (Availability::Limited, "limited", "Limited stock"),
    (Availability::OutOfStock, "out_of_stock", "Out of stock"),
];

/// The form value for an availability ("limited").
pub fn availability_value(a: Availability) -> &'static str {
    AVAILABILITY
        .iter()
        .find(|(x, ..)| *x == a)
        .map(|(_, v, _)| *v)
        .unwrap_or("available")
}

/// What the maker reads ("Limited stock").
pub fn availability_label(a: Availability) -> &'static str {
    AVAILABILITY
        .iter()
        .find(|(x, ..)| *x == a)
        .map(|(.., l)| *l)
        .unwrap_or("")
}

/// The add/edit color form's fields, exactly as typed, so a form with a
/// mistake can be shown again without losing anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorFields {
    pub name: String,
    /// What the color picker sent: `#rrggbb`.
    pub hex: String,
    /// `available`, `limited` or `out_of_stock`.
    pub availability: String,
}

impl Default for ColorFields {
    /// A blank "add a color" form. The picker can't be blank, so it starts
    /// on a neutral grey.
    fn default() -> Self {
        Self {
            name: String::new(),
            hex: "#808080".into(),
            availability: "available".into(),
        }
    }
}

impl ColorFields {
    pub fn from_form(form: &FormData) -> Self {
        Self {
            name: form.text("name"),
            hex: form.text("hex"),
            availability: form.text("availability"),
        }
    }

    pub fn from_swatch(swatch: &Swatch) -> Self {
        Self {
            name: swatch.name.clone(),
            hex: swatch.hex.to_string(),
            availability: availability_value(swatch.availability).into(),
        }
    }

    /// The swatch these fields describe, or every problem in the maker's words.
    pub fn to_swatch(&self) -> Result<Swatch, Vec<String>> {
        let mut problems = Vec::new();
        if self.name.trim().is_empty() {
            problems.push("Give the color a name.".to_string());
        }
        let hex = Hex::parse(&self.hex)
            .map_err(|e| problems.push(e.to_string()))
            .ok();
        let availability = AVAILABILITY
            .iter()
            .find(|(_, value, _)| *value == self.availability)
            .map(|(a, ..)| *a);
        if availability.is_none() {
            problems.push("Choose whether the color is available.".to_string());
        }
        match (hex, availability) {
            (Some(hex), Some(availability)) if problems.is_empty() => Ok(Swatch {
                name: self.name.trim().to_string(),
                hex,
                availability,
            }),
            _ => Err(problems),
        }
    }

    /// The availability `<select>`, with the current value selected.
    pub fn availability_choices(&self) -> Vec<Choice> {
        AVAILABILITY
            .iter()
            .map(|&(_, value, label)| Choice {
                value,
                label,
                selected: value == self.availability,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pairs: &[(&str, &str)]) -> FormData {
        FormData::new(
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    #[test]
    fn part_rows_are_read_by_number() {
        let rows = form(&[
            ("part_count", "2"),
            ("part_original_0", "Tip"),
            ("part_name_0", " Overlay "),
            ("part_palette_0", "Biothane"),
            ("part_remove_1", "on"),
            ("part_original_1", "Keeper"),
            ("part_name_1", "Keeper"),
            ("part_palette_1", "Biothane"),
        ])
        .part_rows();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].name.as_str(), rows[0].remove), ("Overlay", false));
        assert_eq!(
            (rows[1].original.as_str(), rows[1].remove),
            ("Keeper", true)
        );
        assert!(form(&[("part_count", "lots")]).part_rows().is_empty());
        assert_eq!(
            form(&[("part_count", "99999999")]).part_rows().len(),
            MAX_ROWS
        );
    }

    #[test]
    fn component_rows_are_read_by_number_or_not_at_all() {
        assert_eq!(form(&[("piece_count", "0")]).component_rows(), None);
        let rows = form(&[
            ("comp_rows", "2"),
            ("comp_kind_0", "keeper"),
            ("comp_label_0", " Keeper "),
            ("comp_at_0", "40"),
            ("comp_part_0", "Strap"),
            ("comp_remove_1", "on"),
        ])
        .component_rows()
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (
                rows[0].kind.as_str(),
                rows[0].label.as_str(),
                rows[0].at.as_str()
            ),
            ("keeper", "Keeper", "40")
        );
        assert!(!rows[0].remove && rows[1].remove);
    }

    #[test]
    fn piece_rows_are_read_by_number() {
        let rows = form(&[
            ("piece_count", "2"),
            ("piece_label_0", " Clip "),
            ("piece_shape_0", "circle"),
            ("piece_x_0", "120"),
            ("piece_r_0", "9"),
            ("piece_fill_0", "part:Hardware"),
            ("piece_remove_0", "on"),
            ("piece_label_1", "Keeper"),
        ])
        .piece_rows();
        assert_eq!(rows.len(), 2);
        let clip = &rows[0];
        assert_eq!(
            (
                clip.label.as_str(),
                clip.shape.as_str(),
                clip.x.as_str(),
                clip.r.as_str()
            ),
            ("Clip", "circle", "120", "9")
        );
        assert!(clip.remove && clip.w.is_empty());
        assert!(!rows[1].remove);
        assert_eq!(
            form(&[("piece_count", "99999999")]).piece_rows().len(),
            MAX_ROWS
        );
    }

    #[test]
    fn canvas_sizes_are_checked() {
        assert_eq!(size(" 640 ", "width"), Ok(640));
        for bad in ["0", "-5", "12.5", "", "wide", "50000"] {
            assert_eq!(
                size(bad, "width"),
                Err("The width must be a whole number from 1 to 5000.".into()),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn options_select_ignoring_case() {
        let options = OptionView::list(["Biothane", "Hardware finish"], " hardware FINISH");
        assert!(!options[0].selected && options[1].selected);
    }

    #[test]
    fn a_filled_in_form_makes_a_swatch() {
        let fields = ColorFields::from_form(&form(&[
            ("name", "  Juniper "),
            ("hex", "#2F6B5E"),
            ("availability", "limited"),
        ]));
        let swatch = fields.to_swatch().unwrap();
        assert_eq!(swatch.name, "Juniper");
        assert_eq!(swatch.hex.as_str(), "#2f6b5e");
        assert_eq!(swatch.availability, Availability::Limited);
    }

    #[test]
    fn every_problem_is_reported_and_the_input_kept() {
        let fields = ColorFields::from_form(&form(&[
            ("name", " "),
            ("hex", "teal"),
            ("availability", "maybe"),
        ]));
        assert_eq!(
            fields.to_swatch().unwrap_err(),
            vec![
                "Give the color a name.",
                "\"teal\" isn't a color like #1f6f5c.",
                "Choose whether the color is available.",
            ]
        );
        assert_eq!(fields.hex, "teal", "kept as typed, to show again");
    }

    #[test]
    fn a_swatch_round_trips_through_the_form() {
        let mut swatch = Swatch::new("Rose", "#e8829a").unwrap();
        swatch.availability = Availability::OutOfStock;
        let fields = ColorFields::from_swatch(&swatch);
        assert_eq!(fields.availability, "out_of_stock");
        assert_eq!(fields.to_swatch().unwrap(), swatch);

        let selected: Vec<_> = fields
            .availability_choices()
            .into_iter()
            .filter(|c| c.selected)
            .map(|c| c.label)
            .collect();
        assert_eq!(selected, ["Out of stock"]);
    }
}
