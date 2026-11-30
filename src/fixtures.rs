//! Hand-drawn templates for tests (test builds only).
//!
//! These were the first example templates (M4a), drawn shape by shape. The
//! examples are now built from components (M4e-3), but the shapes table,
//! the drag layer and the checks still need templates made of hand-drawn
//! shapes to test against, so they live on here.

use crate::components::{CustomDesign, StrapWidth};
use crate::models::{Fill, Hex, Piece, Shape, Side, Template, Zone};

/// A fixed color for the swivel (it isn't part of the hardware finish here).
const SWIVEL: &str = "#6f747c";
/// Adjustment holes, always dark.
const HOLE: &str = "#2b2b2b";

/// The two tone leash, drawn upright: Strap, Tip, Hardware; 7 shapes
/// (Clip, Swivel, D-ring, Strap, Tip overlay, Top rivet, Bottom rivet).
pub fn leash() -> Template {
    Template {
        name: "Hand-drawn leash".into(),
        width: 240,
        height: 640,
        zones: vec![
            Zone::new("Strap", "Biothane"),
            Zone::new("Tip", "Biothane"),
            Zone::new("Hardware", "Hardware finish"),
        ],
        build: None,
        pieces: leash_pieces(true),
    }
}

/// The two tone collar laid flat: Strap, Tip, Keeper, Hardware; 9 shapes,
/// including a triangle point and three fixed-color holes.
pub fn collar() -> Template {
    Template {
        name: "Hand-drawn collar".into(),
        width: 640,
        height: 160,
        zones: vec![
            Zone::new("Strap", "Biothane"),
            Zone::new("Tip", "Biothane"),
            Zone::new("Keeper", "Biothane"),
            Zone::new("Hardware", "Hardware finish"),
        ],
        build: None,
        pieces: collar_pieces(),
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

/// A one-triangle design at 5/8" (160 × 80, anchor 80,40), slot "Main"
/// (M4g): a triangle keeper pointing toward the tail.
pub fn triangle_design() -> CustomDesign {
    let mut drawing = crate::designs::new_design("Triangle keeper", StrapWidth::W5_8, "Biothane");
    drawing.pieces = vec![Piece::new(
        "Point",
        Shape::Triangle {
            x: 72,
            y: 32,
            w: 16,
            h: 16,
            points: Side::Right,
        },
        Fill::Zone("Main".into()),
    )];
    CustomDesign {
        name: "Triangle keeper".into(),
        drawn_at: StrapWidth::W5_8,
        drawing: Box::new(drawing),
    }
}
