//! Ways to start a new template (M4a): a blank canvas, or a starter shape
//! to build on. Pure: values in, a `Template` out.
//!
//! The example templates in `demo.rs` are made by these same functions, so
//! a "Leash · two tone" starter is exactly the example leash, and there's one
//! place that knows how to draw a basic leash or collar.
//!
//! Starters don't know which palettes exist; the caller says which palette
//! the strap parts and the hardware take their colors from.
//!
//! The first starters (M4a) are drawn shape by shape. The ones added in M4e
//! are built from components (`components.rs`) at a chosen strap width.

use crate::components::{self, StrapWidth};
use crate::models::{Fill, Hex, Piece, Shape, Side, Template, Zone};

/// A fixed color for the swivel (it isn't part of the hardware finish here).
const SWIVEL: &str = "#6f747c";
/// Adjustment holes, always dark.
const HOLE: &str = "#2b2b2b";

/// Canvas size of a blank template when the maker doesn't give one.
pub const BLANK_SIZE: (u32, u32) = (240, 640);

/// How a new template starts (apart from copying an existing one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Starter {
    Blank,
    LeashSingle,
    LeashTwoTone,
    CollarTwoTone,
    /// Built from components (M4e), at a strap width:
    ClassicCollar,
    FiClassicCollar,
    FiQuickReleaseCollar,
    LeashWithHandle,
}

impl Starter {
    pub const ALL: [Starter; 8] = [
        Starter::Blank,
        Starter::LeashSingle,
        Starter::LeashTwoTone,
        Starter::CollarTwoTone,
        Starter::ClassicCollar,
        Starter::FiClassicCollar,
        Starter::FiQuickReleaseCollar,
        Starter::LeashWithHandle,
    ];

    /// Built from components, so the strap width matters.
    pub fn uses_width(self) -> bool {
        self.build_at(StrapWidth::W5_8).is_some()
    }

    fn build_at(self, width: StrapWidth) -> Option<components::Build> {
        Some(match self {
            Starter::ClassicCollar => components::classic_collar(width),
            Starter::FiClassicCollar => components::fi_classic_collar(width),
            Starter::FiQuickReleaseCollar => components::fi_quick_release_collar(width),
            Starter::LeashWithHandle => components::leash_with_handle(width),
            Starter::Blank
            | Starter::LeashSingle
            | Starter::LeashTwoTone
            | Starter::CollarTwoTone => {
                return None;
            }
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
            Starter::LeashWithHandle => "leash-with-handle",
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
            Starter::CollarTwoTone => "Collar · two tone",
            Starter::ClassicCollar => "Collar · classic buckle (built from components)",
            Starter::FiClassicCollar => "Fi collar · classic buckle (built from components)",
            Starter::FiQuickReleaseCollar => "Fi collar · quick release (built from components)",
            Starter::LeashWithHandle => "Leash · with handle (built from components)",
        }
    }

    /// A new template named `name`. Strap-like parts offer `strap_palette`,
    /// the hardware part offers `hardware_palette`. `size` is used only for
    /// a blank canvas (starters have their own), `width` only by starters
    /// built from components.
    pub fn build(
        self,
        name: &str,
        strap_palette: &str,
        hardware_palette: &str,
        size: (u32, u32),
        width: StrapWidth,
    ) -> Template {
        if let Some(build) = self.build_at(width) {
            return build.template(name, strap_palette, hardware_palette);
        }
        let zone = |zone: &str, palette: &str| Zone::new(zone, palette);
        let (width, height, zones, pieces) = match self {
            Starter::Blank => (size.0, size.1, vec![], vec![]),
            Starter::LeashSingle => (
                240,
                640,
                vec![
                    zone("Strap", strap_palette),
                    zone("Hardware", hardware_palette),
                ],
                leash_pieces(false),
            ),
            Starter::LeashTwoTone => (
                240,
                640,
                vec![
                    zone("Strap", strap_palette),
                    zone("Tip", strap_palette),
                    zone("Hardware", hardware_palette),
                ],
                leash_pieces(true),
            ),
            Starter::CollarTwoTone => (
                640,
                160,
                vec![
                    zone("Strap", strap_palette),
                    zone("Tip", strap_palette),
                    zone("Keeper", strap_palette),
                    zone("Hardware", hardware_palette),
                ],
                collar_pieces(),
            ),
            Starter::ClassicCollar
            | Starter::FiClassicCollar
            | Starter::FiQuickReleaseCollar
            | Starter::LeashWithHandle => unreachable!("built from components above"),
        };
        Template {
            name: name.trim().to_string(),
            width,
            height,
            zones,
            pieces,
        }
    }
}

fn zone(name: &str) -> Fill {
    Fill::Zone(name.to_string())
}

fn fixed(hex: &str) -> Fill {
    Fill::Fixed(Hex::parse(hex).expect("starter hex is valid"))
}

fn piece(label: &str, shape: Shape, fill: Fill) -> Piece {
    Piece::new(label, shape, fill)
}

/// The clip end of a leash, drawn vertically: a snap clip and swivel above a
/// D-ring, the strap hanging below, and two rivets holding the fold. Clip,
/// D-ring and rivets are one "Hardware" part, so they always match.
fn leash_pieces(with_tip: bool) -> Vec<Piece> {
    let mut pieces = vec![
        piece(
            "Clip",
            Shape::RoundedEnd {
                x: 105,
                y: 20,
                w: 30,
                h: 100,
                end: Side::Top,
            },
            zone("Hardware"),
        ),
        piece(
            "Swivel",
            Shape::Rect {
                x: 110,
                y: 120,
                w: 20,
                h: 22,
            },
            fixed(SWIVEL),
        ),
        piece(
            "D-ring",
            Shape::Rect {
                x: 92,
                y: 142,
                w: 56,
                h: 18,
            },
            zone("Hardware"),
        ),
        piece(
            "Strap",
            Shape::Rect {
                x: 100,
                y: 152,
                w: 40,
                h: 488,
            },
            zone("Strap"),
        ),
    ];
    if with_tip {
        // The overlay folded around the D-ring, rounded where it ends.
        pieces.push(piece(
            "Tip overlay",
            Shape::RoundedEnd {
                x: 100,
                y: 152,
                w: 40,
                h: 110,
                end: Side::Bottom,
            },
            zone("Tip"),
        ));
    }
    pieces.push(piece(
        "Top rivet",
        Shape::Circle {
            cx: 120,
            cy: 185,
            r: 7,
        },
        zone("Hardware"),
    ));
    pieces.push(piece(
        "Bottom rivet",
        Shape::Circle {
            cx: 120,
            cy: 220,
            r: 7,
        },
        zone("Hardware"),
    ));
    pieces
}

/// A collar laid flat: buckle on the left, a rounded overlay and a keeper
/// near it, adjustment holes, and a pointed end on the right. The strap and
/// its point are two pieces in ONE part, so they always match.
fn collar_pieces() -> Vec<Piece> {
    vec![
        piece(
            "Strap",
            Shape::Rect {
                x: 60,
                y: 60,
                w: 480,
                h: 40,
            },
            zone("Strap"),
        ),
        piece(
            "Pointed end",
            Shape::Triangle {
                x: 540,
                y: 60,
                w: 40,
                h: 40,
                points: Side::Right,
            },
            zone("Strap"),
        ),
        piece(
            "Tip overlay",
            Shape::RoundedEnd {
                x: 60,
                y: 60,
                w: 110,
                h: 40,
                end: Side::Right,
            },
            zone("Tip"),
        ),
        piece(
            "Keeper",
            Shape::Rect {
                x: 190,
                y: 54,
                w: 22,
                h: 52,
            },
            zone("Keeper"),
        ),
        piece(
            "Buckle",
            Shape::Rect {
                x: 28,
                y: 48,
                w: 32,
                h: 64,
            },
            zone("Hardware"),
        ),
        piece(
            "Rivet",
            Shape::Circle {
                cx: 120,
                cy: 80,
                r: 6,
            },
            zone("Hardware"),
        ),
        piece(
            "Hole 1",
            Shape::Circle {
                cx: 400,
                cy: 80,
                r: 4,
            },
            fixed(HOLE),
        ),
        piece(
            "Hole 2",
            Shape::Circle {
                cx: 440,
                cy: 80,
                r: 4,
            },
            fixed(HOLE),
        ),
        piece(
            "Hole 3",
            Shape::Circle {
                cx: 480,
                cy: 80,
                r: 4,
            },
            fixed(HOLE),
        ),
    ]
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
