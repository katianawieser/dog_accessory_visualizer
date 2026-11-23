//! Template pages (M4a): the list, "new template", and the editor page with
//! settings (name, canvas) and parts (zones and the palette each offers).
//! Editing the shapes themselves comes in M4b; this page lists them.
//!
//! - `/templates`: every template drawn with example colors; drafts marked.
//! - `/templates/new`: start blank, from a starter shape, or as a copy.
//! - `/templates/{id}`: preview, problems, settings, parts, shapes, delete.
//!
//! Templates with problems save fine: they're drafts. The problems are
//! listed on the page, and (M5) customers only see templates without any.
//! Forms follow Post/Redirect/Get, as everywhere in the app.

use askama::Template;
use axum::Form;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};

use super::forms::{FormData, OptionView, size};
use super::palettes::ChipView;
use super::{AppError, AppState, render};
use crate::db::DbError;
use crate::editing::{PartRow, apply_parts, pieces_using};
use crate::models::{Design, Fill, Palette, Shape, Side, Template as Product, TemplateId};
use crate::render;
use crate::starters::{BLANK_SIZE, Starter};

// ---------------------------------------------------------------------------
// Shared pieces
// ---------------------------------------------------------------------------

/// A template drawn with example colors (`Design::starter`), and those colors.
struct Preview {
    /// SVG markup from `render::svg`, which escapes all text itself, so the
    /// page includes it unescaped.
    svg: String,
    zones: Vec<(String, Option<ChipView>)>,
}

fn preview(template: &Product, palettes: &[Palette]) -> Preview {
    let design = Design::starter(template, palettes);
    Preview {
        svg: render::svg(template, &design, palettes),
        zones: design
            .summary(template, palettes)
            .into_iter()
            .map(|(zone, swatch)| (zone.to_string(), swatch.map(ChipView::of)))
            .collect(),
    }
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

/// Database refusals the maker can fix (a repeated name) become a message
/// for the form; anything else is a real error.
fn form_problem(e: DbError) -> Result<String, AppError> {
    match e {
        DbError::Duplicate { .. } | DbError::Invalid(_) => Ok(e.to_string()),
        other => Err(other.into()),
    }
}

/// "Rounded end (bottom) · 40×110 at (100, 152)", for the shapes list.
pub fn describe_shape(shape: &Shape) -> String {
    let side = |s: Side| match s {
        Side::Top => "top",
        Side::Bottom => "bottom",
        Side::Left => "left",
        Side::Right => "right",
    };
    match *shape {
        Shape::Rect { x, y, w, h } => format!("Rectangle · {w}×{h} at ({x}, {y})"),
        Shape::RoundedEnd { x, y, w, h, end } => {
            format!("Rounded end ({}) · {w}×{h} at ({x}, {y})", side(end))
        }
        Shape::Triangle { x, y, w, h, points } => {
            format!("Triangle pointing {} · {w}×{h} at ({x}, {y})", side(points))
        }
        Shape::Circle { cx, cy, r } => format!("Circle · radius {r} at ({cx}, {cy})"),
    }
}

/// Sensible palette defaults for a starter: hardware takes a palette whose
/// name says "hardware" or "metal" (else the last one), the strap takes the
/// first other palette (else the same one).
pub fn default_palettes(names: &[&str]) -> (String, String) {
    let is_metal = |n: &str| {
        let n = n.to_lowercase();
        n.contains("hardware") || n.contains("metal")
    };
    let hardware = names
        .iter()
        .find(|n| is_metal(n))
        .or(names.last())
        .copied()
        .unwrap_or("");
    let strap = names
        .iter()
        .find(|n| **n != hardware)
        .or(names.first())
        .copied()
        .unwrap_or("");
    (strap.to_string(), hardware.to_string())
}

// ---------------------------------------------------------------------------
// /templates
// ---------------------------------------------------------------------------

struct TemplateCard {
    href: String,
    name: String,
    preview: Preview,
    /// How many problems: more than 0 means it's a draft.
    problems: usize,
}

#[derive(Template)]
#[template(path = "templates.html")]
struct TemplatesPage {
    cards: Vec<TemplateCard>,
}

/// `/` goes to the templates (the customer view will get its own address).
pub async fn home() -> Redirect {
    Redirect::to("/templates")
}

pub async fn list(State(state): State<AppState>) -> Result<Response, AppError> {
    let palettes = all_palettes(&state).await?;
    let cards = state
        .db
        .list_templates()
        .await?
        .iter()
        .map(|saved| TemplateCard {
            href: format!("/templates/{}", saved.id.0),
            name: saved.item.name.clone(),
            preview: preview(&saved.item, &palettes),
            problems: saved.item.problems(&palettes).len(),
        })
        .collect();
    render(StatusCode::OK, TemplatesPage { cards })
}

// ---------------------------------------------------------------------------
// /templates/new
// ---------------------------------------------------------------------------

/// The "new template" form as typed, kept after a mistake.
struct NewFields {
    name: String,
    /// A starter's key, or "copy".
    start: String,
    /// The id of the template to copy, as text.
    copy_of: String,
    strap_palette: String,
    hardware_palette: String,
    width: String,
    height: String,
}

struct StartOption {
    value: &'static str,
    label: &'static str,
    checked: bool,
}

#[derive(Template)]
#[template(path = "template_new.html")]
struct NewTemplatePage {
    fields: NewFields,
    starts: Vec<StartOption>,
    copy_checked: bool,
    copies: Vec<OptionView>,
    strap_palettes: Vec<OptionView>,
    hardware_palettes: Vec<OptionView>,
    errors: Vec<String>,
}

async fn new_page(
    state: &AppState,
    status: StatusCode,
    fields: NewFields,
    errors: Vec<String>,
) -> Result<Response, AppError> {
    let palettes = all_palettes(state).await?;
    let names: Vec<&str> = palettes.iter().map(|p| p.name.as_str()).collect();
    let templates = state.db.list_templates().await?;
    render(
        status,
        NewTemplatePage {
            starts: Starter::ALL
                .iter()
                .map(|s| StartOption {
                    value: s.key(),
                    label: s.label(),
                    checked: fields.start == s.key(),
                })
                .collect(),
            copy_checked: fields.start == "copy",
            copies: templates
                .iter()
                .map(|t| OptionView {
                    value: t.id.0.to_string(),
                    label: t.item.name.clone(),
                    selected: fields.copy_of == t.id.0.to_string(),
                })
                .collect(),
            strap_palettes: OptionView::list(names.iter().copied(), &fields.strap_palette),
            hardware_palettes: OptionView::list(names.iter().copied(), &fields.hardware_palette),
            fields,
            errors,
        },
    )
}

/// `GET /templates/new`, or `?from=3` to start as a copy of template 3.
pub async fn new_form(
    State(state): State<AppState>,
    Query(query): Query<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let from = query
        .iter()
        .find(|(k, _)| k == "from")
        .map(|(_, v)| v.clone());
    let palettes = all_palettes(&state).await?;
    let names: Vec<&str> = palettes.iter().map(|p| p.name.as_str()).collect();
    let (strap_palette, hardware_palette) = default_palettes(&names);
    let fields = NewFields {
        name: String::new(),
        start: if from.is_some() {
            "copy".into()
        } else {
            Starter::Blank.key().into()
        },
        copy_of: from.unwrap_or_default(),
        strap_palette,
        hardware_palette,
        width: BLANK_SIZE.0.to_string(),
        height: BLANK_SIZE.1.to_string(),
    };
    new_page(&state, StatusCode::OK, fields, vec![]).await
}

pub async fn create(
    State(state): State<AppState>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let form = FormData::new(pairs);
    let fields = NewFields {
        name: form.text("name"),
        start: form.text("start"),
        copy_of: form.text("copy_of"),
        strap_palette: form.text("strap_palette"),
        hardware_palette: form.text("hardware_palette"),
        width: form.text("width"),
        height: form.text("height"),
    };
    let new = match build_new(&state, &fields).await? {
        Ok(template) => template,
        Err(errors) => {
            return new_page(&state, StatusCode::UNPROCESSABLE_ENTITY, fields, errors).await;
        }
    };
    match state.db.create_template(&new).await {
        Ok(id) => Ok(Redirect::to(&format!("/templates/{}", id.0)).into_response()),
        Err(e) => {
            let message = form_problem(e)?;
            new_page(
                &state,
                StatusCode::UNPROCESSABLE_ENTITY,
                fields,
                vec![message],
            )
            .await
        }
    }
}

/// The template the "new" form describes, or the maker's mistakes.
async fn build_new(
    state: &AppState,
    f: &NewFields,
) -> Result<Result<Product, Vec<String>>, AppError> {
    let mut errors = Vec::new();
    if f.name.is_empty() {
        errors.push("Give the template a name.".to_string());
    }
    let template = if f.start == "copy" {
        match f.copy_of.parse::<i64>() {
            Ok(id) => match state.db.get_template(TemplateId(id)).await {
                Ok(saved) => Some(Product {
                    name: f.name.clone(),
                    ..saved.item
                }),
                Err(DbError::NotFound { .. }) => {
                    errors.push("That template no longer exists; choose another.".into());
                    None
                }
                Err(e) => return Err(e.into()),
            },
            Err(_) => {
                errors.push("Choose a template to copy.".into());
                None
            }
        }
    } else if let Some(starter) = Starter::from_key(&f.start) {
        let blank_size = if starter == Starter::Blank {
            match (size(&f.width, "width"), size(&f.height, "height")) {
                (Ok(w), Ok(h)) => Some((w, h)),
                (w, h) => {
                    errors.extend(w.err());
                    errors.extend(h.err());
                    None
                }
            }
        } else {
            if all_palettes(state).await?.is_empty() {
                errors.push("Add a palette under Colors before using a starter shape.".into());
            }
            Some(BLANK_SIZE)
        };
        blank_size.map(|size| starter.build(&f.name, &f.strap_palette, &f.hardware_palette, size))
    } else {
        errors.push("Choose how to start.".into());
        None
    };
    Ok(match template {
        Some(t) if errors.is_empty() => Ok(t),
        _ => Err(errors),
    })
}

// ---------------------------------------------------------------------------
// /templates/{id}
// ---------------------------------------------------------------------------

/// The settings form as typed.
struct SettingsFields {
    name: String,
    width: String,
    height: String,
}

struct PartView {
    index: usize,
    original: String,
    name: String,
    palettes: Vec<OptionView>,
    /// Shapes colored by this part ("Tip overlay"); empty for the new row.
    used_by: String,
    remove: bool,
}

struct PieceView {
    label: String,
    shape: String,
    /// The part that colors it, or None for a fixed color.
    zone: Option<String>,
    /// The fixed color, for the dot.
    fixed_hex: Option<String>,
}

#[derive(Template)]
#[template(path = "template_edit.html")]
struct EditPage {
    id: i64,
    name: String,
    preview: Preview,
    problems: Vec<String>,
    settings: SettingsFields,
    settings_errors: Vec<String>,
    parts: Vec<PartView>,
    part_count: usize,
    parts_errors: Vec<String>,
    pieces: Vec<PieceView>,
}

/// What a re-shown editor page keeps from a failed form.
#[derive(Default)]
struct Kept {
    settings: Option<(SettingsFields, Vec<String>)>,
    parts: Option<(Vec<PartRow>, Vec<String>)>,
}

async fn edit_page(
    state: &AppState,
    id: TemplateId,
    status: StatusCode,
    kept: Kept,
) -> Result<Response, AppError> {
    let saved = state.db.get_template(id).await?;
    let template = &saved.item;
    let palettes = all_palettes(state).await?;
    let names: Vec<&str> = palettes.iter().map(|p| p.name.as_str()).collect();

    let (settings, settings_errors) = kept.settings.unwrap_or_else(|| {
        let s = SettingsFields {
            name: template.name.clone(),
            width: template.width.to_string(),
            height: template.height.to_string(),
        };
        (s, vec![])
    });
    let (mut rows, parts_errors) = kept
        .parts
        .unwrap_or_else(|| (PartRow::of(template), vec![]));
    // The empty "add a part" row, offering the first palette.
    if rows
        .last()
        .is_none_or(|r| !r.original.is_empty() || !r.name.is_empty())
    {
        let (strap, _) = default_palettes(&names);
        rows.push(PartRow {
            palette: strap,
            ..PartRow::default()
        });
    }
    let parts: Vec<PartView> = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| PartView {
            index,
            used_by: if row.original.is_empty() {
                String::new()
            } else {
                pieces_using(template, &row.original).join(", ")
            },
            palettes: OptionView::list(names.iter().copied(), &row.palette),
            original: row.original,
            name: row.name,
            remove: row.remove,
        })
        .collect();

    render(
        status,
        EditPage {
            id: id.0,
            name: template.name.clone(),
            preview: preview(template, &palettes),
            problems: template
                .problems(&palettes)
                .iter()
                .map(ToString::to_string)
                .collect(),
            settings,
            settings_errors,
            part_count: parts.len(),
            parts,
            parts_errors,
            pieces: template
                .pieces
                .iter()
                .map(|p| PieceView {
                    label: p.label.clone(),
                    shape: describe_shape(&p.shape),
                    zone: match &p.fill {
                        Fill::Zone(z) => Some(z.clone()),
                        Fill::Fixed(_) => None,
                    },
                    fixed_hex: match &p.fill {
                        Fill::Fixed(hex) => Some(hex.to_string()),
                        Fill::Zone(_) => None,
                    },
                })
                .collect(),
        },
    )
}

pub async fn edit(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    edit_page(&state, TemplateId(id), StatusCode::OK, Kept::default()).await
}

/// `POST /templates/{id}/settings`: name and canvas size.
pub async fn settings(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let id = TemplateId(id);
    let mut template = state.db.get_template(id).await?.item;
    let form = FormData::new(pairs);
    let fields = SettingsFields {
        name: form.text("name"),
        width: form.text("width"),
        height: form.text("height"),
    };

    let mut errors = Vec::new();
    if fields.name.is_empty() {
        errors.push("Give the template a name.".to_string());
    }
    match (size(&fields.width, "width"), size(&fields.height, "height")) {
        (Ok(w), Ok(h)) => (template.width, template.height) = (w, h),
        (w, h) => {
            errors.extend(w.err());
            errors.extend(h.err());
        }
    }
    if errors.is_empty() {
        template.name = fields.name.clone();
        match state.db.update_template(id, &template).await {
            Ok(()) => return Ok(Redirect::to(&format!("/templates/{}", id.0)).into_response()),
            Err(e) => errors.push(form_problem(e)?),
        }
    }
    let kept = Kept {
        settings: Some((fields, errors)),
        ..Kept::default()
    };
    edit_page(&state, id, StatusCode::UNPROCESSABLE_ENTITY, kept).await
}

/// `POST /templates/{id}/parts`: rename, add, remove parts; change palettes.
pub async fn parts(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let id = TemplateId(id);
    let template = state.db.get_template(id).await?.item;
    let palettes = all_palettes(&state).await?;
    let rows = FormData::new(pairs).part_rows();
    let errors = match apply_parts(&template, &rows, &palettes) {
        Ok(changed) => match state.db.update_template(id, &changed).await {
            Ok(()) => {
                return Ok(Redirect::to(&format!("/templates/{}#parts", id.0)).into_response());
            }
            Err(e) => vec![form_problem(e)?],
        },
        Err(errors) => errors,
    };
    let kept = Kept {
        parts: Some((rows, errors)),
        ..Kept::default()
    };
    edit_page(&state, id, StatusCode::UNPROCESSABLE_ENTITY, kept).await
}

pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    state.db.delete_template(TemplateId(id)).await?;
    Ok(Redirect::to("/templates").into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_described_in_words() {
        assert_eq!(
            describe_shape(&Shape::RoundedEnd {
                x: 100,
                y: 152,
                w: 40,
                h: 110,
                end: Side::Bottom
            }),
            "Rounded end (bottom) · 40×110 at (100, 152)"
        );
        assert_eq!(
            describe_shape(&Shape::Triangle {
                x: 1,
                y: 2,
                w: 3,
                h: 4,
                points: Side::Right
            }),
            "Triangle pointing right · 3×4 at (1, 2)"
        );
        assert_eq!(
            describe_shape(&Shape::Circle { cx: 5, cy: 6, r: 7 }),
            "Circle · radius 7 at (5, 6)"
        );
        assert_eq!(
            describe_shape(&Shape::Rect {
                x: 0,
                y: 0,
                w: 1,
                h: 2
            }),
            "Rectangle · 1×2 at (0, 0)"
        );
    }

    #[test]
    fn hardware_gets_the_metal_palette_and_straps_another() {
        assert_eq!(
            default_palettes(&["Biothane", "Hardware finish"]),
            ("Biothane".into(), "Hardware finish".into())
        );
        assert_eq!(
            default_palettes(&["Metals", "Webbing", "Biothane"]),
            ("Webbing".into(), "Metals".into())
        );
        // One palette: both use it. None: both empty.
        assert_eq!(
            default_palettes(&["Biothane"]),
            ("Biothane".into(), "Biothane".into())
        );
        assert_eq!(default_palettes(&[]), (String::new(), String::new()));
    }
}
