//! Component designs (M4g): components a maker draws herself from shapes,
//! next to the built-in ones (keeper, nameplate, Fi mount…). Pure.
//!
//! A design is stored and edited as a small [`Template`]: its parts are the
//! design's color **slots** (when the design is placed on a template, each
//! slot is filled by one of that template's parts, M4g-2), its pieces are
//! its shapes. So the template editor, the shapes table, the live preview,
//! dragging and every check work for designs unchanged.
//!
//! The **canvas centre is the anchor**: the point that sits on the strap's
//! middle line at the component's place along the strap. The strap runs
//! left to right through it. A design is drawn at one strap width; placed
//! on a template with another width, it's scaled by the ratio (Katiana's
//! choice), like the built-in components.

use crate::components::StrapWidth;
use crate::models::{Fill, Piece, Shape, Template, Zone};

/// The slot a new design starts with.
pub const FIRST_SLOT: &str = "Main";

/// The point of a design's canvas that sits on the strap's middle line.
pub fn anchor(design: &Template) -> (u32, u32) {
    (design.width / 2, design.height / 2)
}

/// A new design at `width`: a canvas ten strap widths long and five across
/// (room for most things that sit on a strap), with one slot offering
/// `palette` and one shape to start from: a keeper-sized rounded rectangle
/// on the anchor, so the canvas is never empty.
pub fn new_design(name: &str, width: StrapWidth, palette: &str) -> Template {
    let w = width.mm();
    let (canvas_w, canvas_h) = (10 * w, 5 * w);
    let (along, across) = ((w * 3).div_ceil(4), (w * 13).div_ceil(10));
    Template {
        name: name.trim().to_string(),
        width: canvas_w,
        height: canvas_h,
        zones: vec![Zone::new(FIRST_SLOT, palette)],
        build: None,
        pieces: vec![Piece::new(
            "Shape 1",
            Shape::RoundedRect {
                x: (canvas_w - along) / 2,
                y: (canvas_h - across) / 2,
                w: along,
                h: across,
                r: w / 5,
            },
            Fill::Zone(FIRST_SLOT.into()),
        )],
    }
}

/// SVG drawn behind a design in its editor (never part of the design): the
/// strap at the design's width, running through the anchor, and a dashed
/// line across it at the anchor.
pub fn reference_svg(design: &Template, width: StrapWidth) -> String {
    let (ax, ay) = anchor(design);
    let w = width.mm();
    let top = ay.saturating_sub(w / 2);
    format!(
        r#"<g class="reference" pointer-events="none"><rect x="0" y="{top}" width="{cw}" height="{w}"/><line x1="{ax}" y1="0" x2="{ax}" y2="{ch}"/></g>"#,
        cw = design.width,
        ch = design.height,
    )
}

/// `svg` (from `render::svg`) with `underlay` drawn first, behind every shape.
pub fn with_underlay(svg: &str, underlay: &str) -> String {
    match svg.find("</title>") {
        Some(at) => {
            let at = at + "</title>".len();
            format!("{}{underlay}{}", &svg[..at], &svg[at..])
        }
        None => svg.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn a_new_design_is_ready_and_centred_on_the_anchor() {
        for width in StrapWidth::ALL {
            let design = new_design(" Charm ", width, "Biothane");
            assert_eq!(design.name, "Charm");
            assert!(design.problems(&demo::palettes()).is_empty(), "{width:?}");
            let Shape::RoundedRect { x, y, w, h, .. } = design.pieces[0].shape else {
                panic!("a rounded rectangle");
            };
            let (ax, ay) = anchor(&design);
            // Centred on the anchor, give or take a unit of rounding.
            assert!((x + w / 2).abs_diff(ax) <= 1 && (y + h / 2).abs_diff(ay) <= 1);
        }
    }

    #[test]
    fn the_reference_strap_goes_behind_the_shapes() {
        let design = new_design("Charm", StrapWidth::W5_8, "Biothane");
        let reference = reference_svg(&design, StrapWidth::W5_8);
        // 160 × 80 canvas, a 16 mm strap through the middle.
        assert!(reference.contains(r#"<rect x="0" y="32" width="160" height="16"/>"#));
        assert!(reference.contains(r#"<line x1="80" y1="0" x2="80" y2="80"/>"#));
        let svg = "<svg><title>t</title><path/></svg>";
        assert_eq!(
            with_underlay(svg, "<g/>"),
            "<svg><title>t</title><g/><path/></svg>"
        );
    }
}
