//! Ways to start a new template: a blank canvas, or a template built from
//! components (`components.rs`) at a chosen strap width. Pure: values in, a
//! `Template` out.
//!
//! The example templates in `demo.rs` are made by these same functions, so
//! a "Leash · two tone" starter is exactly the example leash.
//!
//! Starters don't know which palettes exist; the caller says which palette
//! the strap parts and the hardware take their colors from.
//!
//! (The first starters, M4a, were drawn shape by shape. Since M4e-3 every
//! starter is built from components, so its width can change later; the
//! hand-drawn ones live on as test fixtures in `fixtures.rs`.)

use crate::components::{self, StrapWidth};
use crate::models::Template;

/// Canvas size of a blank template when the maker doesn't give one.
pub const BLANK_SIZE: (u32, u32) = (240, 640);

/// How a new template starts (apart from copying an existing one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Starter {
    Blank,
    LeashSingle,
    LeashTwoTone,
    CollarTwoTone,
    ClassicCollar,
    FiClassicCollar,
    FiQuickReleaseCollar,
}

impl Starter {
    pub const ALL: [Starter; 7] = [
        Starter::Blank,
        Starter::LeashSingle,
        Starter::LeashTwoTone,
        Starter::ClassicCollar,
        Starter::CollarTwoTone,
        Starter::FiClassicCollar,
        Starter::FiQuickReleaseCollar,
    ];

    /// Built from components, so the strap width matters.
    pub fn uses_width(self) -> bool {
        self != Starter::Blank
    }

    fn build_at(self, width: StrapWidth) -> Option<components::Build> {
        Some(match self {
            Starter::Blank => return None,
            Starter::LeashSingle => components::leash(width, false),
            Starter::LeashTwoTone => components::leash(width, true),
            Starter::ClassicCollar => components::classic_collar(width, false),
            Starter::CollarTwoTone => components::classic_collar(width, true),
            Starter::FiClassicCollar => components::fi_classic_collar(width),
            Starter::FiQuickReleaseCollar => components::fi_quick_release_collar(width),
        })
    }

    /// The value a form sends.
    pub fn key(self) -> &'static str {
        match self {
            Starter::Blank => "blank",
            Starter::LeashSingle => "leash-single",
            Starter::LeashTwoTone => "leash-two-tone",
            Starter::CollarTwoTone => "collar-two-tone",
            Starter::ClassicCollar => "classic-collar",
            Starter::FiClassicCollar => "fi-classic-collar",
            Starter::FiQuickReleaseCollar => "fi-quick-release-collar",
        }
    }

    pub fn from_key(key: &str) -> Option<Starter> {
        Starter::ALL.into_iter().find(|s| s.key() == key)
    }

    /// What the maker reads.
    pub fn label(self) -> &'static str {
        match self {
            Starter::Blank => "Blank canvas",
            Starter::LeashSingle => "Leash · single color",
            Starter::LeashTwoTone => "Leash · two tone",
            Starter::ClassicCollar => "Collar · classic buckle",
            Starter::CollarTwoTone => "Collar · two tone",
            Starter::FiClassicCollar => "Fi collar · classic buckle",
            Starter::FiQuickReleaseCollar => "Fi collar · quick release",
        }
    }

    /// A new template named `name`. Strap-like parts offer `strap_palette`,
    /// hardware parts `hardware_palette`. `size` is used only for a blank
    /// canvas (built ones fit their own), `width` only by built ones.
    pub fn build(
        self,
        name: &str,
        strap_palette: &str,
        hardware_palette: &str,
        size: (u32, u32),
        width: StrapWidth,
    ) -> Template {
        match self.build_at(width) {
            Some(build) => build.template(name, strap_palette, hardware_palette),
            None => Template {
                name: name.trim().to_string(),
                width: size.0,
                height: size.1,
                zones: vec![],
                build: None,
                pieces: vec![],
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn every_starter_but_blank_is_a_valid_template() {
        let palettes = demo::palettes();
        for starter in Starter::ALL {
            let t = starter.build(
                "New",
                demo::BIOTHANE,
                demo::HARDWARE,
                (100, 50),
                StrapWidth::W5_8,
            );
            let problems = t.problems(&palettes);
            if starter == Starter::Blank {
                // A blank canvas has no parts yet: that's its one problem.
                assert_eq!(problems, vec![crate::models::TemplateProblem::NoZones]);
                assert_eq!((t.width, t.height), (100, 50));
            } else {
                assert_eq!(problems, vec![], "{}", starter.label());
            }
        }
    }

    #[test]
    fn starters_use_the_palettes_they_are_given() {
        let t = Starter::LeashTwoTone.build(
            " My leash ",
            "Webbing",
            "Metals",
            BLANK_SIZE,
            StrapWidth::W1,
        );
        assert_eq!(t.name, "My leash");
        let palettes: Vec<_> = t
            .zones
            .iter()
            .map(|z| (z.name.as_str(), z.palette.as_str()))
            .collect();
        assert_eq!(
            palettes,
            [
                ("Strap", "Webbing"),
                ("Tip", "Webbing"),
                ("Hardware", "Metals")
            ]
        );
    }

    #[test]
    fn keys_round_trip() {
        for starter in Starter::ALL {
            assert_eq!(Starter::from_key(starter.key()), Some(starter));
        }
        assert_eq!(Starter::from_key("teapot"), None);
    }
}
