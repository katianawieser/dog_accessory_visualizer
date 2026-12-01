//! Draws a template, colored by a design, as an SVG image.
//!
//! Pure: values in, a string out. The same function will serve the maker's
//! live preview and the customer's view (M4), so both always look identical.
//!
//! Every piece becomes an SVG `<path>`, even rectangles and circles. One
//! element type means one code path for outlines, hover and tap targets, and
//! the shape math lives in one testable function, [`path_data`].
//!
//! Colorable pieces carry `data-zone="Strap"`; the customer page's small
//! script (M5) only has to read that attribute to know what was tapped.
//! Every piece also carries its position in the drawing, `data-piece="3"`,
//! so the maker's editor (M4c) can jump from a shape to its row, and a
//! shape drawn by a component (M4e) says which: `data-component="2"`.

use crate::models::{Design, Fill, Palette, Shape, Side, Template};
use std::fmt::Write;

/// Drawn in a zone with no color yet: a pale neutral, so "not chosen" is
/// visible but doesn't look like a real color.
pub const UNPAINTED: &str = "#ebe7df";
/// Outline around every piece, so light colors stay visible on a light page.
const OUTLINE: &str = "#2b2b2b";

/// The whole SVG document for `template` colored by `design`.
pub fn svg(template: &Template, design: &Design, palettes: &[Palette]) -> String {
    drawing(template, design, palettes, None)
}

/// The same drawing with each colorable piece a link (M5): `link(part)` is
/// where tapping that part goes, so "tap a part" works without JavaScript.
/// Each link is named for the part, for screen readers and keyboards.
pub fn svg_with_links(
    template: &Template,
    design: &Design,
    palettes: &[Palette],
    link: &dyn Fn(&str) -> String,
) -> String {
    drawing(template, design, palettes, Some(link))
}

fn drawing(
    template: &Template,
    design: &Design,
    palettes: &[Palette],
    link: Option<&dyn Fn(&str) -> String>,
) -> String {
    let mut out = String::new();
    // `write!` into a String can't fail, hence the `let _`.
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" role="img" aria-labelledby="title"><title id="title">{name}</title>"#,
        w = template.width,
        h = template.height,
        name = escape(&template.name),
    );
    // The build's shapes first (each knowing its component), then the
    // maker's custom shapes on top.
    let built = template
        .build
        .as_ref()
        .map(|b| b.pieces_by_component())
        .unwrap_or_default();
    let drawn = built
        .into_iter()
        .map(|(component, piece)| (Some(component), piece))
        .chain(template.pieces.iter().cloned().map(|piece| (None, piece)));
    for (index, (component, piece)) in drawn.enumerate() {
        let piece = &piece;
        let component = component.map_or(String::new(), |c| format!(r#" data-component="{c}""#));
        let d = path_data(&piece.shape);
        let label = escape(&piece.label);
        // A ring is drawn as a thick line in its color, over a slightly
        // thicker dark line, so its edges show like any piece's outline.
        // The dark line is only looks: it doesn't take clicks or taps.
        let paint = |color: &str| match piece.ring {
            Some(t) => format!(
                r#"fill="none" stroke="{color}" stroke-width="{t}" stroke-linejoin="round""#
            ),
            None => format!(r#"fill="{color}" stroke="{OUTLINE}" stroke-width="1""#),
        };
        if let Some(t) = piece.ring {
            let _ = write!(
                out,
                r#"<path class="ring-edge" d="{d}" fill="none" stroke="{OUTLINE}" stroke-width="{edge}" stroke-linejoin="round" pointer-events="none"/>"#,
                edge = t + 2,
            );
        }
        match &piece.fill {
            Fill::Zone(zone) => {
                let (fill, color_name) = match design.swatch_for(template, palettes, zone) {
                    Some(s) => (s.hex.as_str(), s.name.as_str()),
                    None => (UNPAINTED, "no color yet"),
                };
                if let Some(link) = link {
                    let _ = write!(
                        out,
                        r#"<a href="{href}" class="tap" aria-label="{zone}: {color}">"#,
                        href = escape(&link(zone)),
                        zone = escape(zone),
                        color = escape(color_name),
                    );
                }
                // The tooltip/accessible name reads "Tip: Lilac".
                let _ = write!(
                    out,
                    r#"<path class="zone" data-piece="{index}"{component} data-zone="{zone}" d="{d}" {paint}><title>{label}: {color}</title></path>"#,
                    zone = escape(zone),
                    color = escape(color_name),
                    paint = paint(fill),
                );
                if link.is_some() {
                    out.push_str("</a>");
                }
            }
            Fill::Fixed(hex) => {
                let _ = write!(
                    out,
                    r#"<path class="fixed" data-piece="{index}"{component} d="{d}" {paint}><title>{label}</title></path>"#,
                    paint = paint(hex.as_str()),
                );
            }
        }
    }
    out.push_str("</svg>");
    out
}

/// The SVG path ("d" attribute) that draws one shape.
///
/// Path commands used: M = move to, H/V = line across/down to, L = line to,
/// A = arc (radius, radius, rotation, large-arc flag, sweep flag, end point),
/// Z = close. With SVG's y axis pointing down, sweep flag 1 means clockwise
/// on screen, which is what every arc here uses.
pub fn path_data(shape: &Shape) -> String {
    match *shape {
        Shape::Rect { x, y, w, h } => {
            let (x, y, w, h) = (f(x), f(y), f(w), f(h));
            format!("M{x} {y}H{r}V{b}H{x}Z", r = x + w, b = y + h)
        }
        Shape::RoundedEnd { x, y, w, h, end } => {
            let (x, y, w, h) = (f(x), f(y), f(w), f(h));
            let (right, bottom) = (x + w, y + h);
            match end {
                // Straight down both sides, half circle across the bottom
                // from the right side back to the left.
                Side::Bottom => {
                    let r = w / 2.0;
                    let arc_y = bottom - r;
                    format!("M{x} {y}H{right}V{arc_y}A{r} {r} 0 0 1 {x} {arc_y}Z")
                }
                Side::Top => {
                    let r = w / 2.0;
                    let arc_y = y + r;
                    format!("M{x} {bottom}V{arc_y}A{r} {r} 0 0 1 {right} {arc_y}V{bottom}Z")
                }
                Side::Right => {
                    let r = h / 2.0;
                    let arc_x = right - r;
                    format!("M{x} {y}H{arc_x}A{r} {r} 0 0 1 {arc_x} {bottom}H{x}Z")
                }
                Side::Left => {
                    let r = h / 2.0;
                    let arc_x = x + r;
                    format!("M{right} {bottom}H{arc_x}A{r} {r} 0 0 1 {arc_x} {y}H{right}Z")
                }
            }
        }
        Shape::Triangle { x, y, w, h, points } => {
            let (x, y, w, h) = (f(x), f(y), f(w), f(h));
            let (right, bottom) = (x + w, y + h);
            let (mid_x, mid_y) = (x + w / 2.0, y + h / 2.0);
            match points {
                Side::Top => format!("M{mid_x} {y}L{right} {bottom}L{x} {bottom}Z"),
                Side::Bottom => format!("M{x} {y}L{right} {y}L{mid_x} {bottom}Z"),
                Side::Left => format!("M{x} {mid_y}L{right} {y}L{right} {bottom}Z"),
                Side::Right => format!("M{x} {y}L{right} {mid_y}L{x} {bottom}Z"),
            }
        }
        // Two half circles: left point → right point → back.
        Shape::Circle { cx, cy, r } => {
            let (cx, cy, r) = (f(cx), f(cy), f(r));
            let (left, right) = (cx - r, cx + r);
            format!("M{left} {cy}A{r} {r} 0 1 1 {right} {cy}A{r} {r} 0 1 1 {left} {cy}Z")
        }
        // Clockwise from the top edge: each corner is a quarter circle.
        Shape::RoundedRect { x, y, w, h, r } => {
            let (x, y, w, h) = (f(x), f(y), f(w), f(h));
            let r = f(r).min(w / 2.0).min(h / 2.0);
            let (right, bottom) = (x + w, y + h);
            format!(
                "M{a} {y}H{b}A{r} {r} 0 0 1 {right} {c}V{d}A{r} {r} 0 0 1 {b} {bottom}H{a}A{r} {r} 0 0 1 {x} {d}V{c}A{r} {r} 0 0 1 {a} {y}Z",
                a = x + r,
                b = right - r,
                c = y + r,
                d = bottom - r,
            )
        }
        // Clockwise from the top edge: each corner is a 45° cut.
        Shape::Clipped { x, y, w, h, cut } => {
            let (x, y, w, h) = (f(x), f(y), f(w), f(h));
            let c = f(cut).min(w / 2.0).min(h / 2.0);
            let (right, bottom) = (x + w, y + h);
            format!(
                "M{a} {y}H{b}L{right} {cy}V{d}L{b} {bottom}H{a}L{x} {d}V{cy}Z",
                a = x + c,
                b = right - c,
                cy = y + c,
                d = bottom - c,
            )
        }
    }
}

/// Coordinates are whole numbers, but half-widths (radii, midpoints) aren't.
/// f64's Display prints `20` for 20.0 and `12.5` for 12.5, which is what SVG wants.
fn f(n: u32) -> f64 {
    f64::from(n)
}

/// Makes user text (names, labels) safe inside SVG text and attributes.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use crate::models::{Piece, Swatch, Zone};

    #[test]
    fn rect_path() {
        assert_eq!(
            path_data(&Shape::Rect {
                x: 10,
                y: 20,
                w: 30,
                h: 40
            }),
            "M10 20H40V60H10Z"
        );
    }

    #[test]
    fn rounded_end_paths() {
        let at = |end| {
            path_data(&Shape::RoundedEnd {
                x: 10,
                y: 20,
                w: 30,
                h: 40,
                end,
            })
        };
        // 30 wide → radius 15; the arc starts 15 above the bottom.
        assert_eq!(at(Side::Bottom), "M10 20H40V45A15 15 0 0 1 10 45Z");
        assert_eq!(at(Side::Top), "M10 60V35A15 15 0 0 1 40 35V60Z");
        // 40 tall → radius 20, for the sideways ones.
        assert_eq!(at(Side::Right), "M10 20H20A20 20 0 0 1 20 60H10Z");
        assert_eq!(at(Side::Left), "M40 60H30A20 20 0 0 1 30 20H40Z");
    }

    #[test]
    fn triangle_paths() {
        let pointing = |points| {
            path_data(&Shape::Triangle {
                x: 0,
                y: 0,
                w: 10,
                h: 20,
                points,
            })
        };
        assert_eq!(pointing(Side::Top), "M5 0L10 20L0 20Z");
        assert_eq!(pointing(Side::Bottom), "M0 0L10 0L5 20Z");
        assert_eq!(pointing(Side::Left), "M0 10L10 0L10 20Z");
        assert_eq!(pointing(Side::Right), "M0 0L10 10L0 20Z");
    }

    #[test]
    fn circle_path_and_half_pixel_radius() {
        assert_eq!(
            path_data(&Shape::Circle {
                cx: 50,
                cy: 20,
                r: 5
            }),
            "M45 20A5 5 0 1 1 55 20A5 5 0 1 1 45 20Z"
        );
        // An odd width gives a .5 radius, printed without trailing zeros.
        assert_eq!(
            path_data(&Shape::RoundedEnd {
                x: 0,
                y: 0,
                w: 25,
                h: 30,
                end: Side::Bottom
            }),
            "M0 0H25V17.5A12.5 12.5 0 0 1 0 17.5Z"
        );
    }

    #[test]
    fn zones_use_the_chosen_color_or_unpainted() {
        let template = &crate::fixtures::leash(); // two tone, hand-drawn
        let palettes = demo::palettes();
        let mut design = Design::new();
        design
            .paint(template, &palettes, "Strap", "Juniper")
            .unwrap();

        let svg = svg(template, &design, &palettes);
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
        assert!(svg.contains(r#"data-zone="Strap" d=""#));
        assert!(svg.contains(r##"fill="#2f6b5e""##), "Juniper's hex");
        assert!(svg.contains(r#"data-zone="Tip" d="M"#));
        assert!(
            svg.contains(&format!(r#"fill="{UNPAINTED}""#)),
            "tip not chosen yet"
        );
        assert!(svg.contains("<title>Tip overlay: no color yet</title>"));
    }

    #[test]
    fn fixed_pieces_are_not_tappable() {
        let template = &crate::fixtures::collar();
        let svg = svg(template, &Design::new(), &demo::palettes());
        // Every fixed piece is drawn, and none of them carries a zone.
        let fixed = template
            .pieces
            .iter()
            .filter(|p| matches!(p.fill, Fill::Fixed(_)))
            .count();
        assert_eq!(svg.matches(r#"class="fixed""#).count(), fixed);
        assert!(!svg.contains(r#"data-zone="" "#));
        for (i, path) in svg.split("<path ").skip(1).enumerate() {
            let is_fixed = matches!(template.pieces[i].fill, Fill::Fixed(_));
            assert_eq!(path.contains("data-zone"), !is_fixed, "piece {i}");
        }
    }

    #[test]
    fn every_piece_is_numbered_in_drawing_order() {
        let template = &crate::fixtures::leash();
        let svg = svg(template, &Design::new(), &demo::palettes());
        for i in 0..template.pieces.len() {
            assert_eq!(svg.matches(&format!(r#" data-piece="{i}" "#)).count(), 1);
        }
        assert!(!svg.contains(&format!(r#"data-piece="{}""#, template.pieces.len())));
    }

    #[test]
    fn user_text_is_escaped() {
        let template = Template {
            name: "Tom & Jerry's <leash>".into(),
            width: 10,
            height: 10,
            zones: vec![Zone::new("\"Strap\"", "Mine & yours")],
            build: None,
            pieces: vec![Piece {
                label: "<b>".into(),
                shape: Shape::Rect {
                    x: 0,
                    y: 0,
                    w: 10,
                    h: 10,
                },
                fill: Fill::Zone("\"Strap\"".into()),
                ring: None,
            }],
        };
        let palettes = vec![Palette {
            name: "Mine & yours".into(),
            swatches: vec![Swatch::new("Red & Gold", "#f00").unwrap()],
        }];
        let mut design = Design::new();
        design
            .paint(&template, &palettes, "\"Strap\"", "Red & Gold")
            .unwrap();

        let svg = svg(&template, &design, &palettes);
        assert!(svg.contains("<title id=\"title\">Tom &amp; Jerry&#39;s &lt;leash&gt;</title>"));
        assert!(svg.contains(r#"data-zone="&quot;Strap&quot;""#));
        assert!(svg.contains("<title>&lt;b&gt;: Red &amp; Gold</title>"));
    }

    #[test]
    fn rounded_rect_and_clipped_paths() {
        assert_eq!(
            path_data(&Shape::RoundedRect {
                x: 0,
                y: 0,
                w: 40,
                h: 20,
                r: 4
            }),
            "M4 0H36A4 4 0 0 1 40 4V16A4 4 0 0 1 36 20H4A4 4 0 0 1 0 16V4A4 4 0 0 1 4 0Z"
        );
        // A radius over half the shorter side becomes half of it.
        assert_eq!(
            path_data(&Shape::RoundedRect {
                x: 0,
                y: 0,
                w: 40,
                h: 20,
                r: 99
            }),
            path_data(&Shape::RoundedRect {
                x: 0,
                y: 0,
                w: 40,
                h: 20,
                r: 10
            })
        );
        assert_eq!(
            path_data(&Shape::Clipped {
                x: 10,
                y: 0,
                w: 30,
                h: 16,
                cut: 4
            }),
            "M14 0H36L40 4V12L36 16H14L10 12V4Z"
        );
    }

    #[test]
    fn rings_are_outlines_in_their_color() {
        let mut template = crate::fixtures::leash();
        template.pieces.push(
            Piece::new(
                "O-ring",
                Shape::Circle {
                    cx: 120,
                    cy: 300,
                    r: 12,
                },
                Fill::Zone("Hardware".into()),
            )
            .ring(3),
        );
        let n = template.pieces.len() - 1;
        let svg = svg(
            &template,
            &Design::starter(&template, &demo::palettes()),
            &demo::palettes(),
        );
        let ring = svg.split(&format!(r#"data-piece="{n}""#)).nth(1).unwrap();
        assert!(
            ring.contains(r##"fill="none" stroke="#b9bec5" stroke-width="3""##),
            "Silver line"
        );
        // Its dark edge comes first, doesn't take clicks, and isn't numbered.
        assert!(svg.contains(r##"<path class="ring-edge" d="M108 300A12 12 0 1 1 132 300A12 12 0 1 1 108 300Z" fill="none" stroke="#2b2b2b" stroke-width="5" stroke-linejoin="round" pointer-events="none"/>"##));
        assert_eq!(svg.matches("data-piece=").count(), template.pieces.len());
    }

    #[test]
    fn parts_can_be_links_for_tapping() {
        let (template, design, palettes) = (
            crate::fixtures::collar(),
            Design::new(),
            crate::demo::palettes(),
        );
        let svg = svg_with_links(&template, &design, &palettes, &|part| {
            format!("?tap={part}&x=<\"1\">")
        });
        assert!(svg.contains(r#"<a href="?tap=Strap&amp;x=&lt;&quot;1&quot;&gt;" class="tap" aria-label="Strap: no color yet"><path class="zone""#));
        // Fixed-color pieces (holes) aren't links.
        let links = svg.matches("<a ").count();
        let zones = svg.matches(r#"class="zone""#).count();
        assert_eq!(links, zones);
        assert!(
            !svg_with_links(&template, &design, &palettes, &|_| String::new())
                .contains(r#"<a href="" class="tap"><path class="fixed""#)
        );
        // The plain drawing has no links.
        assert!(!super::svg(&template, &design, &palettes).contains("<a "));
    }
}
