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
//! Every piece also carries its position in the template, `data-piece="3"`,
//! so the maker's editor (M4c) can jump from a shape to its row.

use crate::models::{Design, Fill, Palette, Shape, Side, Template};
use std::fmt::Write;

/// Drawn in a zone with no color yet: a pale neutral, so "not chosen" is
/// visible but doesn't look like a real color.
pub const UNPAINTED: &str = "#ebe7df";
/// Outline around every piece, so light colors stay visible on a light page.
const OUTLINE: &str = "#2b2b2b";

/// The whole SVG document for `template` colored by `design`.
pub fn svg(template: &Template, design: &Design, palettes: &[Palette]) -> String {
    let mut out = String::new();
    // `write!` into a String can't fail, hence the `let _`.
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" role="img" aria-labelledby="title"><title id="title">{name}</title>"#,
        w = template.width,
        h = template.height,
        name = escape(&template.name),
    );
    for (index, piece) in template.pieces.iter().enumerate() {
        let d = path_data(&piece.shape);
        let label = escape(&piece.label);
        match &piece.fill {
            Fill::Zone(zone) => {
                let (fill, color_name) = match design.swatch_for(template, palettes, zone) {
                    Some(s) => (s.hex.as_str(), s.name.as_str()),
                    None => (UNPAINTED, "no color yet"),
                };
                // The tooltip/accessible name reads "Tip: Lilac".
                let _ = write!(
                    out,
                    r#"<path class="zone" data-piece="{index}" data-zone="{zone}" d="{d}" fill="{fill}" stroke="{OUTLINE}" stroke-width="1"><title>{label}: {color}</title></path>"#,
                    zone = escape(zone),
                    color = escape(color_name),
                );
            }
            Fill::Fixed(hex) => {
                let _ = write!(
                    out,
                    r#"<path class="fixed" data-piece="{index}" d="{d}" fill="{hex}" stroke="{OUTLINE}" stroke-width="1"><title>{label}</title></path>"#,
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
        let template = &demo::templates()[1]; // two tone leash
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
        let template = &demo::templates()[0];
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
        let template = &demo::templates()[1];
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
            pieces: vec![Piece {
                label: "<b>".into(),
                shape: Shape::Rect {
                    x: 0,
                    y: 0,
                    w: 10,
                    h: 10,
                },
                fill: Fill::Zone("\"Strap\"".into()),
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
}
