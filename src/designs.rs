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

use crate::components::{Axis, Build, Component, Placed, StrapWidth};
use crate::models::{Fill, Piece, Shape, Template, Zone, same_name};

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

/// Space left around a copied component on its design canvas.
const COPY_MARGIN: u32 = 8;

/// "Copy into my own component" (M4g-3): component `index` of `template`'s
/// build as a new design called `name`, drawn at the template's strap width
/// so it looks exactly the same when placed back. Each part it uses becomes
/// a color slot of the same name (offering that part's palette); fixed
/// colors and rings stay. Its shapes are drawn across the strap, around the
/// anchor at the canvas centre, on a canvas just big enough (but at least
/// the default size, so there's room to add to it). None for the strap
/// (everything else sits on it) or a missing component.
pub fn from_component(
    template: &Template,
    index: usize,
    name: &str,
) -> Option<(Template, StrapWidth)> {
    let build = template.build.as_ref()?;
    let placed = build.components.get(index)?;
    if matches!(placed.component, Component::Strap { .. }) {
        return None;
    }
    let width = build.width;
    // At `at` 0, the component's anchor lands on the build's origin.
    let alone = |origin| Build {
        width,
        axis: Axis::Horizontal,
        origin,
        components: vec![Placed {
            at: 0,
            ..placed.clone()
        }],
    };
    // First drawn far from the edges, to measure how far it reaches from
    // its anchor; then again with the anchor at the new canvas's centre.
    const FAR: u32 = 100_000;
    let (mut half_w, mut half_h) = (5 * width.mm(), (5 * width.mm()).div_ceil(2));
    for piece in alone((FAR, FAR)).pieces() {
        let (l, t, r, b) = piece.shape.bounds();
        let ring = piece.ring.unwrap_or(0).div_ceil(2);
        // How far it reaches before/after and above/below the anchor.
        let reach_w = FAR.saturating_sub(l).max(r.saturating_sub(FAR));
        let reach_h = FAR.saturating_sub(t).max(b.saturating_sub(FAR));
        half_w = half_w.max(reach_w + ring + COPY_MARGIN);
        half_h = half_h.max(reach_h + ring + COPY_MARGIN);
    }
    let prefix = format!("{} · ", placed.label);
    let mut slots: Vec<Zone> = Vec::new();
    let pieces = alone((half_w, half_h))
        .pieces()
        .into_iter()
        .map(|mut piece| {
            if let Some(rest) = piece.label.strip_prefix(&prefix) {
                piece.label = rest.to_string();
            }
            if let Fill::Zone(part) = &piece.fill {
                if !slots.iter().any(|z| same_name(&z.name, part)) {
                    let palette = template
                        .zone(part)
                        .map(|z| z.palette.clone())
                        .unwrap_or_default();
                    slots.push(Zone::new(part, &palette));
                }
            }
            piece
        })
        .collect();
    let drawing = Template {
        name: name.trim().to_string(),
        width: 2 * half_w,
        height: 2 * half_h,
        zones: slots,
        build: None,
        pieces,
    };
    Some((drawing, width))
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

    #[test]
    fn a_component_copied_into_a_design_looks_the_same_placed_back() {
        use crate::components::{CustomDesign, fi_classic_collar};
        let template =
            fi_classic_collar(StrapWidth::W3_4).template("Fi", "Biothane", "Hardware finish");
        let build = template.build.as_ref().unwrap();
        let mount = 5; // the Fi mount: keepers, rivets, tracker, brackets
        assert_eq!(build.components[mount].label, "Fi mount");
        let (drawing, width) = from_component(&template, mount, "My Fi mount").unwrap();
        assert_eq!(width, StrapWidth::W3_4);
        assert_eq!(drawing.name, "My Fi mount");
        // Its parts became slots with their palettes; labels lost the prefix.
        let slots: Vec<_> = drawing
            .zones
            .iter()
            .map(|z| (z.name.as_str(), z.palette.as_str()))
            .collect();
        assert_eq!(
            slots,
            [
                ("Fi keeper A", "Biothane"),
                ("Hardware", "Hardware finish"),
                ("Fi keeper B", "Biothane")
            ]
        );
        assert!(drawing.pieces.iter().any(|p| p.label == "tracker"));
        assert!(
            drawing.problems(&demo::palettes()).is_empty(),
            "{:?}",
            drawing.problems(&demo::palettes())
        );

        // Placed back at the same spot with its slots filled by the same
        // parts, it draws exactly the original's shapes.
        let mut copy = build.clone();
        let original = copy.components[mount].clone();
        copy.components[mount].component = Component::Custom {
            design: CustomDesign {
                name: drawing.name.clone(),
                drawn_at: width,
                drawing: Box::new(drawing.clone()),
            },
            slots: drawing
                .zones
                .iter()
                .map(|z| (z.name.clone(), z.name.clone()))
                .collect(),
        };
        let shapes = |b: &Build| -> Vec<Shape> {
            b.pieces_by_component()
                .into_iter()
                .filter(|(c, _)| *c == mount)
                .map(|(_, p)| p.shape)
                .collect()
        };
        let mut before = build.clone();
        before.components[mount] = original;
        assert_eq!(shapes(&copy), shapes(&before));

        // Not the strap; not a missing component.
        assert!(from_component(&template, 0, "Strap").is_none());
        assert!(from_component(&template, 99, "X").is_none());
    }
}
