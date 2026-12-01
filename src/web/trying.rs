//! The customer view (M5): try colors on a template. Read-only: nothing a
//! customer does is saved; the whole state is in the address (see
//! `trying.rs`), so every tap is a plain link and the page works without
//! JavaScript. It has its own layout without the maker's menu, so it can go
//! online later without a redesign.
//!
//! - `GET /try`: the templates customers can try (no problems left).
//! - `GET /try/{id}?…`: one template. Tapping a color links to the same
//!   page with that color in hand; tapping a part links with `tap=<part>`,
//!   which paints it and redirects to the clean address (or shows why not).

use askama::Template;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};

use super::palettes::ChipView;
use super::{AppError, AppState, render};
use crate::models::{Availability, Palette, Template as Product, TemplateId};
use crate::render as draw;
use crate::trying::{Trial, palettes_used};

/// Percent-encode a query value or key (everything but unreserved
/// characters, so names with spaces, `&` or `:` survive the trip).
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The page's address for `trial`, plus `extra` pairs.
fn address(id: i64, trial: &Trial, extra: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(String, String)> = trial.to_pairs();
    pairs.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    if pairs.is_empty() {
        return format!("/try/{id}");
    }
    let query: Vec<String> = pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
        .collect();
    format!("/try/{id}?{}", query.join("&"))
}

async fn all_palettes(state: &AppState) -> Result<Vec<Palette>, AppError> {
    Ok(state
        .db
        .list_palettes()
        .await?
        .into_iter()
        .map(|p| p.item)
        .collect())
}

/// A template customers may see: one that exists, isn't a component
/// design, and has nothing left to fix. Anything else is "not found".
async fn ready_template(
    state: &AppState,
    id: i64,
    palettes: &[Palette],
) -> Result<Product, AppError> {
    let id = TemplateId(id);
    if state.db.design_width(id).await?.is_some() {
        return Err(AppError::NotFound);
    }
    let template = state.db.get_template(id).await?.item;
    if !template.problems(palettes).is_empty() {
        return Err(AppError::NotFound);
    }
    Ok(template)
}

// ---------------------------------------------------------------------------
// /try
// ---------------------------------------------------------------------------

struct Card {
    href: String,
    name: String,
    svg: String,
}

#[derive(Template)]
#[template(path = "try_list.html")]
struct ListPage {
    cards: Vec<Card>,
}

pub async fn list(State(state): State<AppState>) -> Result<Response, AppError> {
    let palettes = all_palettes(&state).await?;
    let cards = state
        .db
        .list_templates()
        .await?
        .into_iter()
        .filter(|saved| saved.item.problems(&palettes).is_empty())
        .map(|saved| {
            let design = Trial::default().design(&saved.item, &palettes);
            Card {
                href: format!("/try/{}", saved.id.0),
                svg: draw::svg(&saved.item, &design, &palettes),
                name: saved.item.name,
            }
        })
        .collect();
    render(StatusCode::OK, ListPage { cards })
}

// ---------------------------------------------------------------------------
// /try/{id}
// ---------------------------------------------------------------------------

/// One part in the summary: its name, its color, and whether the customer
/// chose it (else it's an example color).
struct PartView {
    name: String,
    href: String,
    chip: Option<ChipView>,
    chosen: bool,
}

/// One color button: a link that puts it in hand (or None when it can't
/// be ordered).
struct ColorView {
    chip: ChipView,
    href: Option<String>,
    picked: bool,
}

struct PaletteView {
    name: String,
    colors: Vec<ColorView>,
}

#[derive(Template)]
#[template(path = "try.html")]
struct TryPage {
    name: String,
    svg: String,
    parts: Vec<PartView>,
    palettes: Vec<PaletteView>,
    /// The color in hand, for the hint ("Now tap a part to color it …").
    picked: Option<String>,
    /// Why the last tap didn't paint.
    message: Option<String>,
    start_over: String,
}

pub async fn show(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let palettes = all_palettes(&state).await?;
    let template = ready_template(&state, id, &palettes).await?;
    let trial = Trial::from_query(&pairs);

    // A tapped part: paint it and go to the clean address, or say why not.
    let tapped = pairs
        .iter()
        .find(|(k, _)| k == "tap")
        .map(|(_, v)| v.clone());
    let message = match tapped {
        Some(part) => match trial.tap(&template, &palettes, &part) {
            Ok(next) => return Ok(Redirect::to(&address(id, &next, &[])).into_response()),
            Err(message) => Some(message),
        },
        None => None,
    };

    let design = trial.design(&template, &palettes);
    let tap_link = |part: &str| address(id, &trial, &[("tap", part)]);
    let svg = draw::svg_with_links(&template, &design, &palettes, &tap_link);
    let parts = design
        .summary(&template, &palettes)
        .into_iter()
        .map(|(part, swatch)| PartView {
            name: part.to_string(),
            href: tap_link(part),
            chip: swatch.map(ChipView::of),
            chosen: trial.is_chosen(part),
        })
        .collect();
    let palette_views = palettes_used(&template, &palettes)
        .into_iter()
        .map(|palette| PaletteView {
            name: palette.name.clone(),
            colors: palette
                .swatches
                .iter()
                .map(|swatch| ColorView {
                    chip: ChipView::of(swatch),
                    href: (swatch.availability != Availability::OutOfStock)
                        .then(|| address(id, &trial.pick(&palette.name, &swatch.name), &[])),
                    picked: trial.is_picked(&palette.name, &swatch.name),
                })
                .collect(),
        })
        .collect();
    render(
        StatusCode::OK,
        TryPage {
            name: template.name.clone(),
            svg,
            parts,
            palettes: palette_views,
            picked: trial.picked.as_ref().map(|(_, color)| color.clone()),
            message,
            start_over: format!("/try/{id}"),
        },
    )
}
