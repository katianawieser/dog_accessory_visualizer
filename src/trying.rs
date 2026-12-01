//! Trying colors on a template (M5): "tap a color, then tap a part". Pure:
//! what the customer has chosen in, the next state (or a message) out.
//!
//! The whole state lives in the page's address, so every step is a plain
//! link (works without JavaScript), the back button undoes a tap, and a
//! combination can be shared by copying the address:
//!
//! `?part:Strap=Cherry&part:Tip=Tangerine&palette=Biothane&pick=Cherry`
//!
//! - `part:<part>=<color>`: a color chosen for a part, by name (a part
//!   offers one palette, so the color's name is enough).
//! - `palette` + `pick`: the color in hand, waiting for a part to be tapped.
//!   It stays picked after painting, so one color can go on several parts.
//!
//! Parts nobody chose yet show the example colors (`Design::starter`), so
//! the product never starts grey. Names in an old link that no longer fit
//! (a color renamed, a part removed) are skipped, not an error.

use crate::models::{Availability, Design, ModelError, Palette, Template, same_name};

/// A color in hand: (palette, color) names.
pub type Picked = (String, String);

/// What the customer has chosen so far.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trial {
    /// The color tapped last, waiting for a part.
    pub picked: Option<Picked>,
    /// (part, color) chosen by the customer, in the order chosen.
    pub chosen: Vec<(String, String)>,
}

const PART_PREFIX: &str = "part:";

/// In the template editor (M5c) the same state travels as hidden fields of
/// the drawing form, each name prefixed with this (`try:part:Strap`), so it
/// can't clash with the form's own fields. Never saved.
pub const FORM_PREFIX: &str = "try:";

impl Trial {
    /// The state from an address's query pairs (unknown keys ignored).
    pub fn from_query(pairs: &[(String, String)]) -> Trial {
        let value = |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let mut chosen: Vec<(String, String)> = Vec::new();
        for (key, color) in pairs {
            if let Some(part) = key.strip_prefix(PART_PREFIX) {
                let (part, color) = (part.trim(), color.trim());
                if part.is_empty() || color.is_empty() {
                    continue;
                }
                // A repeated part: the last one wins.
                chosen.retain(|(p, _)| !same_name(p, part));
                chosen.push((part.to_string(), color.to_string()));
            }
        }
        Trial {
            picked: value("palette").zip(value("pick")),
            chosen,
        }
    }

    /// The query pairs for this state, in a stable order: chosen parts,
    /// then the color in hand.
    pub fn to_pairs(&self) -> Vec<(String, String)> {
        let mut pairs: Vec<(String, String)> = self
            .chosen
            .iter()
            .map(|(part, color)| (format!("{PART_PREFIX}{part}"), color.clone()))
            .collect();
        if let Some((palette, color)) = &self.picked {
            pairs.push(("palette".into(), palette.clone()));
            pairs.push(("pick".into(), color.clone()));
        }
        pairs
    }

    /// The state from the editor's form fields (`try:`-prefixed; others ignored).
    pub fn from_form(pairs: &[(String, String)]) -> Trial {
        let ours: Vec<(String, String)> = pairs
            .iter()
            .filter_map(|(k, v)| Some((k.strip_prefix(FORM_PREFIX)?.to_string(), v.clone())))
            .collect();
        Trial::from_query(&ours)
    }

    /// The editor's hidden fields for this state.
    pub fn to_form(&self) -> Vec<(String, String)> {
        self.to_pairs()
            .into_iter()
            .map(|(k, v)| (format!("{FORM_PREFIX}{k}"), v))
            .collect()
    }

    /// Putting the color in hand down (Escape in the editor).
    pub fn put_down(&self) -> Trial {
        Trial {
            picked: None,
            chosen: self.chosen.clone(),
        }
    }

    /// Tapping a color: it's now in hand (tapping it again puts it down).
    pub fn pick(&self, palette: &str, color: &str) -> Trial {
        let again = self
            .picked
            .as_ref()
            .is_some_and(|(p, c)| same_name(p, palette) && same_name(c, color));
        Trial {
            picked: (!again).then(|| (palette.to_string(), color.to_string())),
            chosen: self.chosen.clone(),
        }
    }

    /// Tapping a part: it gets the color in hand, or a message saying why
    /// not, in the customer's words.
    pub fn tap(
        &self,
        template: &Template,
        palettes: &[Palette],
        part: &str,
    ) -> Result<Trial, String> {
        let Some(zone) = template.zone(part) else {
            return Err("That part isn't on this product any more.".into());
        };
        let Some((palette, color)) = &self.picked else {
            return Err("Tap a color first, then the part to color.".into());
        };
        let offered = palettes.iter().find(|p| same_name(&p.name, &zone.palette));
        if !same_name(palette, &zone.palette) {
            let choices = offered
                .map(|p| orderable_names(p).join(", "))
                .unwrap_or_default();
            return Err(format!(
                "{} doesn't come in {color}. It comes in: {choices}.",
                zone.name
            ));
        }
        let mut check = Design::new();
        match check.paint(template, palettes, &zone.name, color) {
            Ok(()) => {}
            Err(ModelError::OutOfStock(name)) => {
                return Err(format!(
                    "{name} is out of stock right now; pick another color."
                ));
            }
            Err(e) => return Err(e.to_string()),
        }
        let mut next = self.clone();
        next.chosen.retain(|(p, _)| !same_name(p, &zone.name));
        next.chosen.push((zone.name.clone(), color.clone()));
        Ok(next)
    }

    /// What to draw: the example colors, then every choice that still fits.
    pub fn design(&self, template: &Template, palettes: &[Palette]) -> Design {
        let mut design = Design::starter(template, palettes);
        for (part, color) in &self.chosen {
            // A stale choice (renamed or out of stock now) keeps the example.
            let _ = design.paint(template, palettes, part, color);
        }
        design
    }

    /// Whether `part` has a color the customer chose (not just an example).
    pub fn is_chosen(&self, part: &str) -> bool {
        self.chosen.iter().any(|(p, _)| same_name(p, part))
    }

    /// Whether this color is the one in hand.
    pub fn is_picked(&self, palette: &str, color: &str) -> bool {
        self.picked
            .as_ref()
            .is_some_and(|(p, c)| same_name(p, palette) && same_name(c, color))
    }
}

/// The names of the colors that can be ordered from a palette.
fn orderable_names(palette: &Palette) -> Vec<&str> {
    palette
        .swatches
        .iter()
        .filter(|s| s.availability != Availability::OutOfStock)
        .map(|s| s.name.as_str())
        .collect()
}

/// The palettes a template's parts offer, each once, in the order of the
/// parts that first offer them (the strap's colors before the hardware's).
pub fn palettes_used<'a>(template: &Template, palettes: &'a [Palette]) -> Vec<&'a Palette> {
    let mut used: Vec<&Palette> = Vec::new();
    for zone in &template.zones {
        if let Some(p) = palettes.iter().find(|p| same_name(&p.name, &zone.palette)) {
            if !used.iter().any(|u| same_name(&u.name, &p.name)) {
                used.push(p);
            }
        }
    }
    used
}

/// The templates customers can try: those with nothing left to fix.
pub fn ready<'a>(templates: &'a [Template], palettes: &[Palette]) -> Vec<&'a Template> {
    templates
        .iter()
        .filter(|t| t.problems(palettes).is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn collar() -> Template {
        demo::templates()
            .into_iter()
            .find(|t| t.zone("Tip").is_some() && t.zone("Keeper").is_some())
            .expect("a two-tone collar example")
    }

    #[test]
    fn the_state_round_trips_through_the_address() {
        let trial = Trial::from_query(&pairs(&[
            ("part:Strap", "Cherry"),
            ("part:Tip", " Lilac "),
            ("part:Strap", "Juniper"), // repeated: the last one wins
            ("palette", "Biothane"),
            ("pick", "Marigold"),
            ("part:", "Nothing"),
            ("other", "ignored"),
        ]));
        assert_eq!(trial.picked, Some(("Biothane".into(), "Marigold".into())));
        assert_eq!(
            trial.chosen,
            vec![
                ("Tip".into(), "Lilac".into()),
                ("Strap".into(), "Juniper".into())
            ]
        );
        assert_eq!(Trial::from_query(&trial.to_pairs()), trial);
        // A pick needs both its palette and its color.
        assert_eq!(
            Trial::from_query(&pairs(&[("pick", "Cherry")])).picked,
            None
        );
    }

    #[test]
    fn tap_a_color_then_a_part() {
        let template = collar();
        let palettes = demo::palettes();
        let start = Trial::default();
        assert_eq!(
            start.tap(&template, &palettes, "Strap").unwrap_err(),
            "Tap a color first, then the part to color."
        );
        let picked = start.pick("Biothane", "Juniper");
        assert!(picked.is_picked("biothane", "JUNIPER"));
        let painted = picked.tap(&template, &palettes, "strap").unwrap();
        assert_eq!(painted.chosen, vec![("Strap".into(), "Juniper".into())]);
        assert!(painted.is_chosen("Strap") && !painted.is_chosen("Tip"));
        // Still in hand: paint the keeper too.
        let both = painted.tap(&template, &palettes, "Keeper").unwrap();
        assert_eq!(both.chosen.len(), 2);
        let design = both.design(&template, &palettes);
        assert_eq!(
            design
                .swatch_for(&template, &palettes, "Strap")
                .unwrap()
                .name,
            "Juniper"
        );
        // The other parts keep their example colors.
        assert!(design.is_complete(&template, &palettes));
        // Tapping the color again puts it down.
        assert_eq!(both.pick("Biothane", "Juniper").picked, None);
    }

    #[test]
    fn a_part_that_doesnt_offer_the_color_says_what_it_comes_in() {
        let template = collar();
        let palettes = demo::palettes();
        let biothane = Trial::default().pick("Biothane", "Cherry");
        let message = biothane.tap(&template, &palettes, "Hardware").unwrap_err();
        assert!(message.starts_with("Hardware doesn't come in Cherry. It comes in: "));
        assert!(message.contains("Silver"));
        // Out of stock (the demo's Rose).
        let rose = Trial::default().pick("Biothane", "Rose");
        assert_eq!(
            rose.tap(&template, &palettes, "Strap").unwrap_err(),
            "Rose is out of stock right now; pick another color."
        );
        assert!(
            Trial::default()
                .pick("Biothane", "Cherry")
                .tap(&template, &palettes, "Nope")
                .is_err()
        );
    }

    #[test]
    fn stale_choices_fall_back_to_the_examples() {
        let template = collar();
        let palettes = demo::palettes();
        let old = Trial::from_query(&pairs(&[("part:Strap", "Plaid"), ("part:Gone", "Cherry")]));
        let design = old.design(&template, &palettes);
        assert_eq!(
            design.summary(&template, &palettes),
            Design::starter(&template, &palettes).summary(&template, &palettes)
        );
    }

    #[test]
    fn customers_see_the_palettes_in_use_and_only_ready_templates() {
        let template = collar();
        let palettes = demo::palettes();
        let used: Vec<_> = palettes_used(&template, &palettes)
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(used, ["Biothane", "Hardware finish"]);

        let mut draft = template.clone();
        draft.zones.clear();
        let all = [template.clone(), draft];
        assert_eq!(ready(&all, &palettes), vec![&all[0]]);
    }

    #[test]
    fn the_editor_carries_the_state_in_prefixed_form_fields() {
        let trial = Trial::default()
            .pick("Biothane", "Moss")
            .tap(&collar(), &demo::palettes(), "Tip")
            .unwrap();
        let fields = trial.to_form();
        assert_eq!(fields[0], ("try:part:Tip".to_string(), "Moss".to_string()));
        let mut form = fields.clone();
        form.push(("piece_count".into(), "3".into())); // the form's own fields
        assert_eq!(Trial::from_form(&form), trial);
        assert_eq!(trial.put_down().picked, None);
        assert_eq!(trial.put_down().chosen, trial.chosen);
    }
}
