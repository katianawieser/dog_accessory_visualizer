//! Reading HTML forms, kept free of web code so it can be unit tested.
//!
//! A browser sends a form as `name=value` pairs. Axum's `Form` extractor can
//! hand us those pairs as a plain list, and [`FormData`] reads from it (the
//! same helper as Munchiko Calendar's).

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
