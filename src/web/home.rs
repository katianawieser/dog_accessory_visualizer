//! The home page: every template, drawn with example colors.
//!
//! Until the template editor (M4) and customer view (M5) exist, this is
//! where the drawings show up, replacing M1/M2's `demo/*.svg` files.

use askama::Template;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;

use super::palettes::{ChipView, PaletteSummary, summaries};
use super::{AppError, AppState, render};
use crate::models::{Design, Palette};
use crate::render;

struct TemplateCard {
    name: String,
    /// The drawing, as SVG markup made by `render::svg` (which escapes all
    /// text itself), so the page includes it unescaped.
    svg: String,
    /// "Strap", "Tip" ... each with the example color it's drawn in.
    zones: Vec<(String, Option<ChipView>)>,
    /// Template checks that fail; shown so a broken template isn't a mystery.
    problems: Vec<String>,
}

#[derive(Template)]
#[template(path = "home.html")]
struct HomePage {
    templates: Vec<TemplateCard>,
    palettes: Vec<PaletteSummary>,
}

pub async fn show(State(state): State<AppState>) -> Result<Response, AppError> {
    let saved_palettes = state.db.list_palettes().await?;
    let templates = state.db.list_templates().await?;
    let palettes: Vec<Palette> = saved_palettes.iter().map(|p| p.item.clone()).collect();

    let cards = templates
        .iter()
        .map(|saved| {
            let template = &saved.item;
            let design = Design::starter(template, &palettes);
            TemplateCard {
                name: template.name.clone(),
                svg: render::svg(template, &design, &palettes),
                zones: design
                    .summary(template, &palettes)
                    .into_iter()
                    .map(|(zone, swatch)| (zone.to_string(), swatch.map(ChipView::of)))
                    .collect(),
                problems: template
                    .problems(&palettes)
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
            }
        })
        .collect();

    render(
        StatusCode::OK,
        HomePage {
            templates: cards,
            palettes: summaries(&saved_palettes, &templates),
        },
    )
}
