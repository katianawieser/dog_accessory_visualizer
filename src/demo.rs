//! Example data: a few templates and a palette, made for this project.
//!
//! These are original, simple examples (not traced from any company's
//! product images or color cards), so the repo can be shared publicly. They
//! give the tests real shapes to check and give `cargo run` something to draw.
//! Hardware is drawn with plain shapes in a fixed metal color until hardware
//! photos arrive (see the roadmap in README.md).

use crate::models::{Fill, Hex, Piece, Shape, Side, Swatch, Template, Zone};

const METAL: &str = "#9aa0a8";
const DARK_METAL: &str = "#6f747c";
const BRASS: &str = "#b8a06a";
const HOLE: &str = "#2b2b2b";

/// The example colors. Names are this project's own.
pub fn palette() -> Vec<Swatch> {
    [
        ("Cherry", "#c8323c"),
        ("Tangerine", "#f07a2a"),
        ("Marigold", "#f2b51d"),
        ("Moss", "#7fa64a"),
        ("Juniper", "#2f6b5e"),
        ("Glacier", "#a9d8d0"),
        ("Sky", "#3da5e0"),
        ("Midnight", "#24345e"),
        ("Lilac", "#b48be0"),
        ("Berry", "#a8325e"),
        ("Sandstone", "#c58a5c"),
        ("Slate", "#6b7280"),
        ("Snow", "#f4f1ea"),
        ("Charcoal", "#2a2a2c"),
    ]
    .into_iter()
    .map(|(name, hex)| Swatch::new(name, hex).expect("example hex is valid"))
    .collect()
}

/// Single color leash, two tone leash, two tone collar.
pub fn templates() -> Vec<Template> {
    vec![leash_single(), leash_two_tone(), collar_two_tone()]
}

fn zone(name: &str) -> Fill {
    Fill::Zone(name.to_string())
}

fn fixed(hex: &str) -> Fill {
    Fill::Fixed(Hex::parse(hex).expect("example hex is valid"))
}

fn piece(label: &str, shape: Shape, fill: Fill) -> Piece {
    Piece { label: label.to_string(), shape, fill }
}

/// The clip end of a leash, drawn vertically: a snap clip and swivel above a
/// D-ring, the strap hanging below, and two rivets holding the fold.
fn leash_pieces(with_tip: bool) -> Vec<Piece> {
    let mut pieces = vec![
        piece(
            "Clip",
            Shape::RoundedEnd { x: 105, y: 20, w: 30, h: 100, end: Side::Top },
            fixed(METAL),
        ),
        piece("Swivel", Shape::Rect { x: 110, y: 120, w: 20, h: 22 }, fixed(DARK_METAL)),
        piece("D-ring", Shape::Rect { x: 92, y: 142, w: 56, h: 18 }, fixed(METAL)),
        piece("Strap", Shape::Rect { x: 100, y: 152, w: 40, h: 488 }, zone("Strap")),
    ];
    if with_tip {
        // The overlay folded around the D-ring, rounded where it ends.
        pieces.push(piece(
            "Tip overlay",
            Shape::RoundedEnd { x: 100, y: 152, w: 40, h: 110, end: Side::Bottom },
            zone("Tip"),
        ));
    }
    pieces.push(piece("Top rivet", Shape::Circle { cx: 120, cy: 185, r: 7 }, fixed(BRASS)));
    pieces.push(piece("Bottom rivet", Shape::Circle { cx: 120, cy: 220, r: 7 }, fixed(BRASS)));
    pieces
}

fn leash_single() -> Template {
    Template {
        name: "Leash: single color".into(),
        width: 240,
        height: 640,
        zones: vec![Zone { name: "Strap".into() }],
        pieces: leash_pieces(false),
    }
}

fn leash_two_tone() -> Template {
    Template {
        name: "Leash: two tone".into(),
        width: 240,
        height: 640,
        zones: vec![Zone { name: "Strap".into() }, Zone { name: "Tip".into() }],
        pieces: leash_pieces(true),
    }
}

/// A collar laid flat: buckle on the left, a rounded overlay and a keeper
/// near it, adjustment holes, and a pointed end on the right. The strap and
/// its point are two pieces in ONE zone, so they always match.
fn collar_two_tone() -> Template {
    Template {
        name: "Collar: two tone".into(),
        width: 640,
        height: 160,
        zones: vec![
            Zone { name: "Strap".into() },
            Zone { name: "Tip".into() },
            Zone { name: "Keeper".into() },
        ],
        pieces: vec![
            piece("Strap", Shape::Rect { x: 60, y: 60, w: 480, h: 40 }, zone("Strap")),
            piece(
                "Pointed end",
                Shape::Triangle { x: 540, y: 60, w: 40, h: 40, points: Side::Right },
                zone("Strap"),
            ),
            piece(
                "Tip overlay",
                Shape::RoundedEnd { x: 60, y: 60, w: 110, h: 40, end: Side::Right },
                zone("Tip"),
            ),
            piece("Keeper", Shape::Rect { x: 190, y: 54, w: 22, h: 52 }, zone("Keeper")),
            piece("Buckle", Shape::Rect { x: 28, y: 48, w: 32, h: 64 }, fixed(METAL)),
            piece("Rivet", Shape::Circle { cx: 120, cy: 80, r: 6 }, fixed(BRASS)),
            piece("Hole 1", Shape::Circle { cx: 400, cy: 80, r: 4 }, fixed(HOLE)),
            piece("Hole 2", Shape::Circle { cx: 440, cy: 80, r: 4 }, fixed(HOLE)),
            piece("Hole 3", Shape::Circle { cx: 480, cy: 80, r: 4 }, fixed(HOLE)),
        ],
    }
}
