//! Palette and color pages: the maker's list of colors for sale.
//!
//! - `/palettes`: every palette with its colors; add a palette.
//! - `/palettes/{id}`: one palette: its colors, add a color, rename, delete.
//! - `/colors/{id}`: edit or delete one color.
//!
//! Every form follows the same pattern ("Post/Redirect/Get"): the form POSTs,
//! and on success the server answers with a redirect to a normal page, so
//! refreshing afterwards doesn't submit the form twice. On a mistake the page
//! is shown again with the input kept, a message, and status 422.
//!
//! The UI says "color"; the code says "swatch" (the model's name).

use askama::Template;
use axum::Form;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};

use super::forms::{Choice, ColorFields, FormData, availability_label};
use super::photos::{self, FoundColor};
use super::{AppError, AppState, render};
use crate::db::DbError;
use crate::models::{
    Availability, Palette, PaletteId, Saved, Swatch, SwatchId, Template as Product, TemplateId,
    same_name,
};

// ---------------------------------------------------------------------------
// Shared views
// ---------------------------------------------------------------------------

/// A color as a small chip: the shade, its name, and a note if it isn't
/// simply available.
pub struct ChipView {
    pub name: String,
    pub hex: String,
    /// "Limited stock" / "Out of stock", or None when available.
    pub note: Option<&'static str>,
    /// CSS class: "available", "limited" or "out-of-stock".
    pub class: &'static str,
}

impl ChipView {
    pub fn of(swatch: &Swatch) -> Self {
        let (note, class) = match swatch.availability {
            Availability::Available => (None, "available"),
            Availability::Limited => (Some(availability_label(Availability::Limited)), "limited"),
            Availability::OutOfStock => (
                Some(availability_label(Availability::OutOfStock)),
                "out-of-stock",
            ),
        };
        Self {
            name: swatch.name.clone(),
            hex: swatch.hex.to_string(),
            note,
            class,
        }
    }
}

/// A palette in a list: name, link, chips, and which templates offer it.
pub struct PaletteSummary {
    pub href: String,
    pub name: String,
    pub chips: Vec<ChipView>,
    pub used_by: String,
}

/// Names of the templates with a zone that offers this palette.
pub fn used_by(palette: &str, templates: &[Saved<TemplateId, Product>]) -> Vec<String> {
    templates
        .iter()
        .filter(|t| t.item.zones.iter().any(|z| same_name(&z.palette, palette)))
        .map(|t| t.item.name.clone())
        .collect()
}

pub fn summaries(
    palettes: &[Saved<PaletteId, Palette>],
    templates: &[Saved<TemplateId, Product>],
) -> Vec<PaletteSummary> {
    palettes
        .iter()
        .map(|p| PaletteSummary {
            href: format!("/palettes/{}", p.id.0),
            name: p.item.name.clone(),
            chips: p.item.swatches.iter().map(ChipView::of).collect(),
            used_by: used_by(&p.item.name, templates).join(", "),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// /palettes
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "palettes.html")]
struct PalettesPage {
    palettes: Vec<PaletteSummary>,
    /// The "new palette" box, kept after a mistake.
    new_name: String,
    errors: Vec<String>,
}

async fn palettes_page(
    state: &AppState,
    status: StatusCode,
    new_name: String,
    errors: Vec<String>,
) -> Result<Response, AppError> {
    let palettes = state.db.list_palettes().await?;
    let templates = state.db.list_templates().await?;
    render(
        status,
        PalettesPage {
            palettes: summaries(&palettes, &templates),
            new_name,
            errors,
        },
    )
}

pub async fn list(State(state): State<AppState>) -> Result<Response, AppError> {
    palettes_page(&state, StatusCode::OK, String::new(), vec![]).await
}

pub async fn create(
    State(state): State<AppState>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let name = FormData::new(pairs).text("name");
    let palette = Palette {
        name: name.clone(),
        swatches: vec![],
    };
    match state.db.create_palette(&palette).await {
        Ok(id) => Ok(Redirect::to(&format!("/palettes/{}", id.0)).into_response()),
        Err(e) => {
            let message = form_problem(e)?;
            palettes_page(
                &state,
                StatusCode::UNPROCESSABLE_ENTITY,
                name,
                vec![message],
            )
            .await
        }
    }
}

/// Database refusals the maker can fix (a repeated or empty name) become a
/// message for the form; anything else is a real error.
fn form_problem(e: DbError) -> Result<String, AppError> {
    match e {
        DbError::Duplicate { .. } | DbError::Invalid(_) => Ok(e.to_string()),
        other => Err(other.into()),
    }
}

// ---------------------------------------------------------------------------
// /palettes/{id}
// ---------------------------------------------------------------------------

struct ColorRow {
    edit_href: String,
    chip: ChipView,
    /// Thumbnail of the material photo, if there is one.
    thumb: Option<String>,
}

#[derive(Template)]
#[template(path = "palette.html")]
struct PalettePage {
    id: i64,
    name: String,
    colors: Vec<ColorRow>,
    /// Templates offering this palette; while there are any it can't be deleted.
    used_by: Vec<String>,
    /// The rename box, and its problems.
    rename_value: String,
    rename_errors: Vec<String>,
    /// The "add a color" form, and its problems.
    new_color: ColorFields,
    choices: Vec<Choice>,
    color_errors: Vec<String>,
}

/// What a re-shown palette page should keep from a failed form.
#[derive(Default)]
struct Kept {
    rename: Option<(String, Vec<String>)>,
    color: Option<(ColorFields, Vec<String>)>,
}

async fn palette_page(
    state: &AppState,
    id: PaletteId,
    status: StatusCode,
    kept: Kept,
) -> Result<Response, AppError> {
    let palette = state.db.get_palette(id).await?;
    let swatches = state.db.list_swatches(id).await?;
    let templates = state.db.list_templates().await?;
    let photos = state.db.photos_in_palette(id).await?;
    let (rename_value, rename_errors) = kept
        .rename
        .unwrap_or_else(|| (palette.item.name.clone(), vec![]));
    let (new_color, color_errors) = kept.color.unwrap_or_default();
    render(
        status,
        PalettePage {
            id: id.0,
            used_by: used_by(&palette.item.name, &templates),
            name: palette.item.name,
            colors: swatches
                .iter()
                .map(|s| ColorRow {
                    edit_href: format!("/colors/{}", s.id.0),
                    chip: ChipView::of(&s.item),
                    thumb: photos
                        .iter()
                        .find(|p| p.swatch == s.id)
                        .map(|p| format!("/photos/{}/thumb", p.id.0)),
                })
                .collect(),
            rename_value,
            rename_errors,
            choices: new_color.availability_choices(),
            new_color,
            color_errors,
        },
    )
}

pub async fn show(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    palette_page(&state, PaletteId(id), StatusCode::OK, Kept::default()).await
}

pub async fn rename(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let id = PaletteId(id);
    let name = FormData::new(pairs).text("name");
    match state.db.rename_palette(id, &name).await {
        Ok(()) => Ok(Redirect::to(&format!("/palettes/{}", id.0)).into_response()),
        Err(e) => {
            let message = form_problem(e)?;
            let kept = Kept {
                rename: Some((name, vec![message])),
                ..Kept::default()
            };
            palette_page(&state, id, StatusCode::UNPROCESSABLE_ENTITY, kept).await
        }
    }
}

pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let id = PaletteId(id);
    // Note the photos first: once the palette is gone, so are their records.
    let photos = state.db.photos_in_palette(id).await?;
    match state.db.delete_palette(id).await {
        Ok(()) => {
            photos::remove_files(&state, &photos).await;
            Ok(Redirect::to("/palettes").into_response())
        }
        // The page hides the Delete button while templates use the palette
        // and says which ones; a forced request gets that page with 409.
        Err(DbError::InUse { .. }) => {
            palette_page(&state, id, StatusCode::CONFLICT, Kept::default()).await
        }
        Err(e) => Err(e.into()),
    }
}

pub async fn add_color(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let id = PaletteId(id);
    let fields = ColorFields::from_form(&FormData::new(pairs));
    let problem = match fields.to_swatch() {
        Ok(swatch) => match state.db.add_swatch(id, &swatch).await {
            // Back to the palette, scrolled to the add form for the next one.
            Ok(_) => {
                return Ok(Redirect::to(&format!("/palettes/{}#add-color", id.0)).into_response());
            }
            Err(e) => vec![form_problem(e)?],
        },
        Err(problems) => problems,
    };
    let kept = Kept {
        color: Some((fields, problem)),
        ..Kept::default()
    };
    palette_page(&state, id, StatusCode::UNPROCESSABLE_ENTITY, kept).await
}

// ---------------------------------------------------------------------------
// /colors/{id}
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "color_form.html")]
struct ColorPage {
    id: i64,
    palette_href: String,
    palette_name: String,
    /// The color as saved (the form may hold an unsaved, mistaken one).
    saved_hex: String,
    fields: ColorFields,
    choices: Vec<Choice>,
    errors: Vec<String>,
    /// (thumbnail URL, full photo URL)
    photo: Option<(String, String)>,
    /// The main colors in the middle of the photo.
    found: Vec<FoundColor>,
    photo_errors: Vec<String>,
    /// Just set from the photo: say so.
    shade_set: bool,
}

/// What the color page shows besides the saved color.
#[derive(Default)]
struct ColorExtras {
    /// The edit form after a mistake: what was typed, and the problems.
    kept: Option<(ColorFields, Vec<String>)>,
    photo_errors: Vec<String>,
    shade_set: bool,
}

async fn color_page(
    state: &AppState,
    id: SwatchId,
    status: StatusCode,
    extras: ColorExtras,
) -> Result<Response, AppError> {
    let (palette, swatch) = state.db.get_swatch(id).await?;
    let palette_name = state.db.get_palette(palette).await?.item.name;
    let photo = state.db.photo_of(id).await?;
    let found = match &photo {
        Some(photo) => photos::found_colors(state, photo, &swatch.item.hex).await,
        None => Vec::new(),
    };
    let (fields, errors) = extras
        .kept
        .unwrap_or_else(|| (ColorFields::from_swatch(&swatch.item), vec![]));
    render(
        status,
        ColorPage {
            id: id.0,
            palette_href: format!("/palettes/{}", palette.0),
            palette_name,
            saved_hex: swatch.item.hex.to_string(),
            choices: fields.availability_choices(),
            fields,
            errors,
            photo: photo.map(|p| {
                (
                    format!("/photos/{}/thumb", p.id.0),
                    format!("/photos/{}", p.id.0),
                )
            }),
            found,
            photo_errors: extras.photo_errors,
            shade_set: extras.shade_set,
        },
    )
}

/// The color page again after an upload that wasn't usable.
pub async fn color_page_with_photo_problem(
    state: &AppState,
    id: SwatchId,
    (status, message): (StatusCode, String),
) -> Result<Response, AppError> {
    let extras = ColorExtras {
        photo_errors: vec![message],
        ..ColorExtras::default()
    };
    color_page(state, id, status, extras).await
}

pub async fn edit_color(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let shade_set = query.iter().any(|(k, v)| k == "shade" && v == "set");
    let extras = ColorExtras {
        shade_set,
        ..ColorExtras::default()
    };
    color_page(&state, SwatchId(id), StatusCode::OK, extras).await
}

pub async fn update_color(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let id = SwatchId(id);
    // Look it up first: an unknown color is a 404, not a form mistake.
    let (palette, _) = state.db.get_swatch(id).await?;
    let fields = ColorFields::from_form(&FormData::new(pairs));
    let problems = match fields.to_swatch() {
        Ok(swatch) => match state.db.update_swatch(id, &swatch).await {
            Ok(()) => return Ok(Redirect::to(&format!("/palettes/{}", palette.0)).into_response()),
            Err(e) => vec![form_problem(e)?],
        },
        Err(problems) => problems,
    };
    let extras = ColorExtras {
        kept: Some((fields, problems)),
        ..ColorExtras::default()
    };
    color_page(&state, id, StatusCode::UNPROCESSABLE_ENTITY, extras).await
}

pub async fn delete_color(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let id = SwatchId(id);
    let (palette, _) = state.db.get_swatch(id).await?;
    let photo = state.db.photo_of(id).await?;
    state.db.delete_swatch(id).await?;
    photos::remove_files(&state, photo.as_slice()).await;
    Ok(Redirect::to(&format!("/palettes/{}", palette.0)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn used_by_lists_templates_offering_the_palette() {
        let templates: Vec<_> = demo::templates()
            .into_iter()
            .enumerate()
            .map(|(i, t)| Saved {
                id: TemplateId(i as i64),
                item: t,
            })
            .collect();
        // Every example template has hardware; names compare ignoring case.
        assert_eq!(
            used_by("hardware FINISH", &templates).len(),
            templates.len()
        );
        assert_eq!(used_by("Leather", &templates), Vec::<String>::new());
    }
}
