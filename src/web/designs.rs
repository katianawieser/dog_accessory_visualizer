//! The Components page (M4g): component designs the maker draws herself
//! from shapes, to place on templates next to the built-in components.
//!
//! - `GET /components`: every design, drawn on its reference strap, and a
//!   form to start a new one.
//! - `POST /components`: create one (see `designs::new_design`), then edit it.
//! - `/components/{id}` and its forms: the template editor in design mode
//!   (`templates::edit` and friends), since a design is stored as a small
//!   template (migration 0005).
//! - `POST /components/{id}/width`: the strap width it's drawn at.

use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};

use super::forms::{FormData, OptionView};
use super::templates::default_palettes;
use super::{AppError, AppState, render};
use crate::components::StrapWidth;
use crate::db::DbError;
use crate::designs;
use crate::models::{Design, TemplateId};
use crate::render as draw;

struct DesignCard {
    href: String,
    name: String,
    width: String,
    /// SVG from `render::svg` plus the reference strap; escaped by it.
    svg: String,
    problems: usize,
}

#[derive(Template)]
#[template(path = "components.html")]
struct ComponentsPage {
    cards: Vec<DesignCard>,
    name: String,
    widths: Vec<OptionView>,
    errors: Vec<String>,
}

async fn page(
    state: &AppState,
    status: StatusCode,
    name: String,
    width: &str,
    errors: Vec<String>,
) -> Result<Response, AppError> {
    let palettes: Vec<_> = state
        .db
        .list_palettes()
        .await?
        .into_iter()
        .map(|p| p.item)
        .collect();
    let cards = state
        .db
        .list_designs()
        .await?
        .into_iter()
        .map(|(saved, strap)| {
            let design = &saved.item;
            let colors = Design::starter(design, &palettes);
            DesignCard {
                href: format!("/components/{}", saved.id.0),
                name: design.name.clone(),
                width: strap.label(),
                svg: designs::with_underlay(
                    &draw::svg(design, &colors, &palettes),
                    &designs::reference_svg(design, strap),
                ),
                problems: design.problems(&palettes).len(),
            }
        })
        .collect();
    render(
        status,
        ComponentsPage {
            cards,
            name,
            widths: StrapWidth::ALL
                .iter()
                .map(|w| OptionView {
                    value: w.key().into(),
                    label: w.label(),
                    selected: w.key() == width,
                })
                .collect(),
            errors,
        },
    )
}

pub async fn list(State(state): State<AppState>) -> Result<Response, AppError> {
    page(
        &state,
        StatusCode::OK,
        String::new(),
        StrapWidth::W5_8.key(),
        vec![],
    )
    .await
}

/// `POST /components`: a new design with one color slot (offering the strap
/// palette) and one shape to start from.
pub async fn create(
    State(state): State<AppState>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let form = FormData::new(pairs);
    let (name, width_key) = (form.text("name"), form.text("strap_width"));
    let width = StrapWidth::from_key(&width_key).ok_or(AppError::BadRequest)?;
    if name.is_empty() {
        let errors = vec!["Give the component a name.".to_string()];
        return page(
            &state,
            StatusCode::UNPROCESSABLE_ENTITY,
            name,
            &width_key,
            errors,
        )
        .await;
    }
    let palettes = state.db.list_palettes().await?;
    let names: Vec<&str> = palettes.iter().map(|p| p.item.name.as_str()).collect();
    if names.is_empty() {
        let errors = vec!["Add a palette under Colors first.".to_string()];
        return page(
            &state,
            StatusCode::UNPROCESSABLE_ENTITY,
            name,
            &width_key,
            errors,
        )
        .await;
    }
    let (strap_palette, _) = default_palettes(&names);
    let design = designs::new_design(&name, width, &strap_palette);
    match state.db.create_design(&design, width).await {
        Ok(id) => Ok(Redirect::to(&format!("/components/{}", id.0)).into_response()),
        Err(e @ DbError::Duplicate { .. }) => {
            let errors = vec![e.to_string()];
            page(
                &state,
                StatusCode::UNPROCESSABLE_ENTITY,
                name,
                &width_key,
                errors,
            )
            .await
        }
        Err(e) => Err(e.into()),
    }
}

/// `POST /components/{id}/width`: draw the design at another strap width.
pub async fn width(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let width = StrapWidth::from_key(&FormData::new(pairs).text("strap_width"))
        .ok_or(AppError::BadRequest)?;
    match state.db.set_design_width(TemplateId(id), width).await {
        Ok(()) => Ok(Redirect::to(&format!("/components/{id}#design")).into_response()),
        Err(DbError::NotFound { .. }) => Err(AppError::NotFound),
        Err(e) => Err(e.into()),
    }
}
