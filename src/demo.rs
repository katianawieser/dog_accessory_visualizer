//! Example data: a few templates and a palette, made for this project.
//!
//! These are original, simple examples (not traced from any company's
//! product images or color cards), so the repo can be shared publicly. They
//! give the tests real shapes to check and give `cargo run` something to draw.
//! Hardware is drawn with plain shapes, colored by a "Hardware finish"
//! palette, until hardware photos arrive (see the roadmap in README.md).
//! The template shapes themselves live in `starters.rs`.

use crate::components::StrapWidth;
use crate::models::{Availability, Palette, Swatch, Template};
use crate::starters::{BLANK_SIZE, Starter};

/// Palette names, shared by the templates' zones.
pub const BIOTHANE: &str = "Biothane";
pub const HARDWARE: &str = "Hardware finish";

/// The example palettes: strap colors, and hardware finishes. Names are
/// this project's own. Berry is "limited" and Rose "out of stock", so both
/// states show up in tests and the demo.
pub fn palettes() -> Vec<Palette> {
    let swatches = |list: &[(&str, &str)]| -> Vec<Swatch> {
        list.iter()
            .map(|&(name, hex)| Swatch::new(name, hex).expect("example hex is valid"))
            .collect()
    };
    let mut biothane = swatches(&[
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
        ("Rose", "#e8829a"),
        ("Sandstone", "#c58a5c"),
        ("Slate", "#6b7280"),
        ("Snow", "#f4f1ea"),
        ("Charcoal", "#2a2a2c"),
    ]);
    for swatch in &mut biothane {
        swatch.availability = match swatch.name.as_str() {
            "Berry" => Availability::Limited,
            "Rose" => Availability::OutOfStock,
            _ => Availability::Available,
        };
    }
    vec![
        Palette {
            name: BIOTHANE.into(),
            swatches: biothane,
        },
        Palette {
            name: HARDWARE.into(),
            swatches: swatches(&[
                ("Silver", "#b9bec5"),
                ("Brass", "#b8a06a"),
                ("Black", "#2a2a2c"),
            ]),
        },
    ]
}

/// The starters (see `starters.rs`) with the example palettes: three drawn
/// shape by shape (M4a), then four built from components at a strap width
/// (M4e), including the two Fi-compatible collars.
pub fn templates() -> Vec<Template> {
    [
        (
            Starter::LeashSingle,
            "Leash: single color",
            StrapWidth::W5_8,
        ),
        (Starter::LeashTwoTone, "Leash: two tone", StrapWidth::W5_8),
        (Starter::CollarTwoTone, "Collar: two tone", StrapWidth::W5_8),
        (
            Starter::ClassicCollar,
            "Collar: classic buckle",
            StrapWidth::W5_8,
        ),
        (
            Starter::FiClassicCollar,
            "Fi collar: classic buckle",
            StrapWidth::W3_4,
        ),
        (
            Starter::FiQuickReleaseCollar,
            "Fi collar: quick release",
            StrapWidth::W1,
        ),
        (
            Starter::LeashWithHandle,
            "Leash: with handle",
            StrapWidth::W5_8,
        ),
    ]
    .into_iter()
    .map(|(starter, name, width)| starter.build(name, BIOTHANE, HARDWARE, BLANK_SIZE, width))
    .collect()
}

/// Saves the example palettes and templates into a brand-new database.
/// Palettes first: the templates' zones refer to them by name.
pub async fn seed(db: &crate::db::Repository) -> crate::db::Result<()> {
    for palette in palettes() {
        db.create_palette(&palette).await?;
    }
    for template in templates() {
        db.create_template(&template).await?;
    }
    Ok(())
}
