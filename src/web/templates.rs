//! Template pages: the list, "new template", and the editor page with
//! settings (name, canvas), parts (zones and the palette each offers; M4a)
//! and the shapes table (M4b).
//!
//! - `/templates`: every template drawn with example colors; drafts marked.
//! - `/templates/new`: start blank, from a starter shape, or as a copy.
//! - `/templates/{id}`: preview, problems, settings, components (built
//!   templates: width, one row per component, the tray), parts, shapes, delete.
//!
//! Components and custom shapes are ONE form (the "drawing form", M4f): one
//! Save, one live preview, one "not saved yet". See `component_rows`.
//!
//! The shapes form is one table for every shape, saved whole. Its Preview
//! and ↑/↓ buttons send the same form but don't save: the page comes back
//! drawn from the unsaved rows, marked "not saved yet". That works without
//! JavaScript.
//!
//! **Live preview (M4c).** With JavaScript, `static/editor.js` sends the
//! shapes form to `POST /templates/{id}/shapes/preview` as the maker types.
//! That returns the right-hand panel as HTML ([`LivePanel`], the same
//! partial the full page includes), and the script swaps it in. So the
//! drawing and every check still come from Rust; the script only carries
//! the form there and the answer back.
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
use crate::component_rows::{
    ComponentRow, DESIGN_PREFIX, KINDS, NEW_PART, STRAP_ENDS, add_component, apply_components,
    apply_drawing, row_of_each_component,
};
use crate::components::{self, Axis, Build, CustomDesign, StrapWidth};
use crate::db::DbError;
use crate::designs;
use crate::editing::{
    FIXED, FIXED_USES, PartRow, PieceRow, SHAPES, SIDES, add_row, apply_parts, duplicate_row,
    move_row, part_fill, pieces_using, row_of_each_piece,
};
use crate::models::{Availability, Design, Palette, Template as Product, TemplateId, same_name};
use crate::render;
use crate::starters::{BLANK_SIZE, Starter};
use crate::trying::{Trial, palettes_used};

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
    preview_in(template, palettes, &Design::starter(template, palettes))
}

/// A template drawn in the colors of `design`, and those colors.
fn preview_in(template: &Product, palettes: &[Palette], design: &Design) -> Preview {
    Preview {
        svg: render::svg(template, design, palettes),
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
    /// A strap width key ("5/8"), for starters built from components.
    strap_width: String,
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
    strap_widths: Vec<OptionView>,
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
            strap_widths: StrapWidth::ALL
                .iter()
                .map(|w| OptionView {
                    value: w.key().into(),
                    label: w.label(),
                    selected: w.key() == fields.strap_width,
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
        strap_width: StrapWidth::W5_8.key().into(),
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
        strap_width: form.text("strap_width"),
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
        let width = StrapWidth::from_key(&f.strap_width);
        if starter.uses_width() && width.is_none() {
            errors.push("Choose a strap width.".into());
        }
        let width = width.unwrap_or(StrapWidth::W5_8);
        blank_size
            .map(|size| starter.build(&f.name, &f.strap_palette, &f.hardware_palette, size, width))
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

/// One row of the shapes form, with its choices.
struct PieceView {
    index: usize,
    /// Counted from 1, as in messages ("Shape 3").
    number: usize,
    row: PieceRow,
    shapes: Vec<RowOption>,
    sides: Vec<OptionView>,
    /// The template's parts, then "fixed color".
    fills: Vec<RowOption>,
    can_up: bool,
    can_down: bool,
}

/// A choice in a shape row's Shape or Color select, with the boxes it uses
/// (`data-uses`), so the editor script can grey out the others when the
/// choice changes without knowing the rule itself.
struct RowOption {
    value: String,
    label: String,
    selected: bool,
    uses: &'static str,
}

/// The choices of a shape row's "Color" select. A part that no longer
/// exists stays listed (marked) rather than silently becoming another.
fn fill_options(template: &Product, fill: &str) -> Vec<RowOption> {
    let chosen = fill.strip_prefix("part:");
    let mut options: Vec<RowOption> = template
        .zones
        .iter()
        .map(|z| RowOption {
            value: part_fill(&z.name),
            label: format!("Part: {}", z.name),
            selected: chosen.is_some_and(|c| same_name(c, &z.name)),
            uses: "",
        })
        .collect();
    if let Some(missing) = chosen.filter(|c| template.zone(c).is_none()) {
        options.push(RowOption {
            value: fill.to_string(),
            label: format!("Part: {missing} (missing)"),
            selected: true,
            uses: "",
        });
    }
    options.push(RowOption {
        value: FIXED.into(),
        label: "Fixed color".into(),
        selected: fill == FIXED,
        uses: FIXED_USES,
    });
    options
}

fn shape_options(chosen: &str) -> Vec<RowOption> {
    SHAPES
        .iter()
        .map(|c| RowOption {
            value: c.value.into(),
            label: c.label.into(),
            selected: c.value == chosen,
            uses: c.uses,
        })
        .collect()
}

fn key_options(keys: &[(&str, &str)], chosen: &str) -> Vec<OptionView> {
    keys.iter()
        .map(|&(value, label)| OptionView {
            value: value.into(),
            label: label.into(),
            selected: value == chosen,
        })
        .collect()
}

fn piece_views(template: &Product, rows: Vec<PieceRow>) -> Vec<PieceView> {
    let last = rows.len().saturating_sub(1);
    rows.into_iter()
        .enumerate()
        .map(|(index, row)| PieceView {
            index,
            number: index + 1,
            shapes: shape_options(&row.shape),
            sides: key_options(&SIDES, &row.side),
            fills: fill_options(template, &row.fill),
            can_up: index > 0,
            can_down: index < last,
            row,
        })
        .collect()
}

/// The right-hand panel: the drawing, what's left to fix, and whether it
/// shows unsaved shapes. The full page includes it; the live preview
/// endpoint sends it alone. Each part carries `data-live` and an id: the
/// script replaces the parts present in a reply and keeps the others.
#[derive(Template)]
#[template(path = "template_live.html")]
struct LivePanel {
    /// The drawing shows the shapes form, not what's saved.
    unsaved: bool,
    /// Why the form's shapes can't be drawn (live preview only; the full
    /// page lists these by the form). The previous drawing stays.
    errors: Vec<String>,
    /// None when the shapes can't be drawn.
    drawing: Option<Drawing>,
    /// Trying colors on the drawing (M5c).
    colors: TryView,
}

/// "Try colors" under the editor's drawing (M5c): the same tap-a-color,
/// tap-a-part as the customer page, decided by the same `Trial`, carried
/// in hidden `try:` fields of the drawing form (the panel is replaced on
/// every preview, so the state comes back with it). Never saved.
struct TryView {
    /// The hidden fields holding the state.
    fields: Vec<(String, String)>,
    /// The color in hand, if any (the script then paints instead of
    /// selecting when a part is clicked).
    picked: Option<String>,
    /// Why the last tap didn't paint.
    message: Option<String>,
    palettes: Vec<TryPalette>,
}

struct TryPalette {
    name: String,
    /// (chip, can be picked, is picked)
    colors: Vec<(ChipView, bool, bool)>,
}

impl TryView {
    fn new(
        template: &Product,
        palettes: &[Palette],
        trial: &Trial,
        message: Option<String>,
    ) -> TryView {
        TryView {
            fields: trial.to_form(),
            picked: trial.picked.as_ref().map(|(_, c)| c.clone()),
            message,
            palettes: palettes_used(template, palettes)
                .into_iter()
                .map(|p| TryPalette {
                    name: p.name.clone(),
                    colors: p
                        .swatches
                        .iter()
                        .map(|s| {
                            (
                                ChipView::of(s),
                                s.availability != Availability::OutOfStock,
                                trial.is_picked(&p.name, &s.name),
                            )
                        })
                        .collect(),
                })
                .collect(),
        }
    }
}

struct Drawing {
    preview: Preview,
    /// For each drawn shape, its row in the form ("0 2 3"), for the
    /// script's click-a-shape-to-find-its-row.
    rows: String,
    problems: Vec<String>,
    /// Built templates only (else None): what the drag layer (M4f-2) needs
    /// to move a component along the strap.
    build: Option<DrawnBuild>,
    /// What "no problems" means here: customers can use a template; a
    /// component design can be placed on templates.
    ready: &'static str,
}

/// A built drawing's data for the editor script, as attribute values.
struct DrawnBuild {
    /// "horizontal" or "vertical": the direction a component slides.
    axis: &'static str,
    /// Where the strap starts on the canvas: "12 40".
    origin: String,
    /// For each drawn component (`data-component`), its row in the form.
    components: String,
    /// Snap points "component:place …" (`Build::snap_points`).
    snap: String,
}

fn joined<T: ToString>(items: impl IntoIterator<Item = T>) -> String {
    items
        .into_iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

impl Drawing {
    /// `rows`: for each custom shape drawn, its row in the shapes form. The
    /// build's shapes are drawn first and have no row (-1).
    /// `components`: for each drawn component, its row in the form (None:
    /// the saved components, one row each).
    /// `design`: for a component design, the strap width it's drawn at (the
    /// reference strap is drawn behind it).
    fn new(
        template: &Product,
        palettes: &[Palette],
        rows: &[usize],
        components: Option<Vec<usize>>,
        design: Option<StrapWidth>,
        colors: &Trial,
    ) -> Drawing {
        let mut preview = preview_in(template, palettes, &colors.design(template, palettes));
        if let Some(width) = design {
            preview.svg =
                designs::with_underlay(&preview.svg, &designs::reference_svg(template, width));
        }
        let built = std::iter::repeat_n("-1".to_string(), template.built_count());
        let build = template.build.as_ref().map(|b| DrawnBuild {
            axis: match b.axis {
                Axis::Horizontal => "horizontal",
                Axis::Vertical => "vertical",
            },
            origin: format!("{} {}", b.origin.0, b.origin.1),
            components: joined(components.unwrap_or_else(|| (0..b.components.len()).collect())),
            snap: joined(
                b.snap_points()
                    .into_iter()
                    .map(|(c, at)| format!("{c}:{at}")),
            ),
        });
        Drawing {
            build,
            ready: if design.is_some() {
                "Ready: this component can be placed on templates."
            } else {
                "Ready: customers will be able to use this template."
            },
            preview,
            rows: built
                .chain(rows.iter().map(ToString::to_string))
                .collect::<Vec<_>>()
                .join(" "),
            problems: template
                .problems(palettes)
                .iter()
                .map(ToString::to_string)
                .collect(),
        }
    }
}

#[derive(Template)]
#[template(path = "template_edit.html")]
struct EditPage {
    id: i64,
    /// Where this page and its forms live: `/templates/3`, or
    /// `/components/9` for a component design (M4g).
    base: String,
    /// A component design: the strap width choices it can be drawn at.
    design: Option<Vec<OptionView>>,
    delete_errors: Vec<String>,
    /// A component just copied into a new design: (name, address).
    copied: Option<(String, String)>,
    /// Shapes can be added here: a component design, not a template.
    own_shapes: bool,
    name: String,
    /// The saved template has problems.
    draft: bool,
    live: LivePanel,
    /// Not built from components: the "Start with a strap" form.
    strap_start: Option<StrapStartView>,
    /// Built from components: its strap width choices and its components.
    build: Option<BuildView>,
    settings: SettingsFields,
    settings_errors: Vec<String>,
    parts: Vec<PartView>,
    part_count: usize,
    parts_errors: Vec<String>,
    pieces: Vec<PieceView>,
    piece_count: usize,
    pieces_errors: Vec<String>,
}

/// The "Strap and components" section of a built template: the width
/// select (its own form), one row per component (part of the drawing
/// form), and the tray.
struct BuildView {
    widths: Vec<OptionView>,
    components: Vec<ComponentView>,
    /// (value, label) of each tray button.
    tray: Vec<(String, String)>,
}

/// One component row, with its choices.
struct ComponentView {
    index: usize,
    row: ComponentRow,
    /// "Keeper", or for the maker's own: "Your component: Triangle keeper".
    kind: String,
    /// A custom component's color slots: (index, slot, part choices).
    slots: Vec<(usize, String, Vec<OptionView>)>,
    /// What the part boxes are called for this kind.
    part_label: &'static str,
    part_b_label: &'static str,
    parts: Vec<OptionView>,
    parts_b: Vec<OptionView>,
    hardware: Vec<RowOption>,
    ends: Vec<OptionView>,
    /// The strap stays: every other component sits on it.
    removable: bool,
}

/// A part select's choices: the template's parts, chosen ignoring case,
/// then "New part “suggested”" (made on save, `NEW_PART`) when there's no
/// part of that name yet. A part that no longer exists stays listed
/// (marked) rather than silently becoming another; nothing chosen yet
/// shows "Choose…".
fn part_options(template: &Product, chosen: &str, suggested: &str) -> Vec<OptionView> {
    let mut options = OptionView::list(template.zones.iter().map(|z| z.name.as_str()), chosen);
    let new = |name: &str| OptionView {
        value: format!("{NEW_PART}{name}"),
        label: format!("New part “{name}”"),
        selected: chosen
            .trim()
            .strip_prefix(NEW_PART)
            .is_some_and(|c| same_name(c.trim(), name)),
    };
    if !suggested.trim().is_empty() && template.zone(suggested).is_none() {
        options.push(new(suggested.trim()));
    }
    // A new part asked for under another name (still unsaved).
    if let Some(other) = chosen.trim().strip_prefix(NEW_PART) {
        if !options.iter().any(|o| o.selected) && template.zone(other).is_none() {
            options.push(new(other.trim()));
        }
        return options;
    }
    if chosen.trim().is_empty() {
        options.insert(
            0,
            OptionView {
                value: String::new(),
                label: "Choose…".into(),
                selected: true,
            },
        );
    } else if template.zone(chosen).is_none() {
        options.push(OptionView {
            value: chosen.to_string(),
            label: format!("{chosen} (missing)"),
            selected: true,
        });
    }
    options
}

/// The tray's buttons, (value, label): the built-in kinds, then the
/// maker's own designs (M4g-2).
fn tray(designs: &[CustomDesign]) -> Vec<(String, String)> {
    KINDS
        .iter()
        .filter(|k| k.in_tray)
        .map(|k| (k.key.to_string(), k.label.to_string()))
        .chain(
            designs
                .iter()
                .map(|d| (format!("{DESIGN_PREFIX}{}", d.name), d.name.clone())),
        )
        .collect()
}

impl BuildView {
    fn of(
        build: &Build,
        template: &Product,
        rows: Vec<ComponentRow>,
        designs: &[CustomDesign],
    ) -> BuildView {
        BuildView {
            widths: StrapWidth::ALL
                .iter()
                .map(|w| OptionView {
                    value: w.key().into(),
                    label: w.label(),
                    selected: *w == build.width,
                })
                .collect(),
            components: rows
                .into_iter()
                .enumerate()
                .map(|(index, row)| {
                    let (part_label, part_b_label) = match row.kind.as_str() {
                        "fi_mount" => ("Keeper A", "Keeper B"),
                        "strap" => ("Part", "Part after the split"),
                        _ => ("Part", ""),
                    };
                    // The name a "New part" choice suggests.
                    let label = row.label.trim();
                    let (suggest_a, suggest_b) = match row.kind.as_str() {
                        "fi_mount" => ("Fi keeper A", "Fi keeper B"),
                        "strap" => ("", "Strap B"),
                        _ => (label, ""),
                    };
                    let one_slot = row.slots.len() == 1;
                    ComponentView {
                        index,
                        kind: match row.kind() {
                            Some(k) if k.key == "custom" => format!("{}: {}", k.label, row.design),
                            Some(k) => k.label.to_string(),
                            None => "Unknown".to_string(),
                        },
                        slots: row
                            .slots
                            .iter()
                            .enumerate()
                            .map(|(j, (slot, part))| {
                                let suggested = if one_slot {
                                    label.to_string()
                                } else {
                                    format!("{label} {slot}")
                                };
                                (j, slot.clone(), part_options(template, part, &suggested))
                            })
                            .collect(),
                        part_label,
                        part_b_label,
                        parts: part_options(template, &row.part, suggest_a),
                        parts_b: part_options(template, &row.part_b, suggest_b),
                        hardware: fill_options(template, &row.hardware),
                        ends: key_options(&STRAP_ENDS, &row.end),
                        removable: row.kind != "strap",
                        row,
                    }
                })
                .collect(),
            tray: tray(designs),
        }
    }
}

/// The "Start with a strap" form, for a template without components.
struct StrapStartView {
    widths: Vec<OptionView>,
    axes: Vec<OptionView>,
    length: String,
    /// The template's parts; "" is "a new part called Strap".
    parts: Vec<OptionView>,
    errors: Vec<String>,
    /// The component tray, as on a built template: each button starts the
    /// strap AND adds that component.
    tray: Vec<(String, String)>,
}

/// The name a new strap part gets.
const NEW_STRAP_PART: &str = "Strap";

const AXES: [(&str, &str); 2] = [
    ("horizontal", "Across (a collar)"),
    ("vertical", "Hanging down (a leash)"),
];

fn axis_of(key: &str) -> Option<Axis> {
    match key {
        "horizontal" => Some(Axis::Horizontal),
        "vertical" => Some(Axis::Vertical),
        _ => None,
    }
}

impl StrapStartView {
    /// The form as typed (`kept`), or with its defaults: 5/8", across, a
    /// collar's length, the part called "Strap" if there is one, else new.
    fn of(
        template: &Product,
        kept: Option<(StrapStartFields, Vec<String>)>,
        designs: &[CustomDesign],
    ) -> StrapStartView {
        let (fields, errors) = kept.unwrap_or_else(|| {
            let fields = StrapStartFields {
                width: StrapWidth::W5_8.key().into(),
                axis: "horizontal".into(),
                length: components::default_strap_length(Axis::Horizontal).to_string(),
                part: template
                    .zone(NEW_STRAP_PART)
                    .map(|z| z.name.clone())
                    .unwrap_or_default(),
            };
            (fields, vec![])
        });
        let mut parts =
            OptionView::list(template.zones.iter().map(|z| z.name.as_str()), &fields.part);
        if template.zone(NEW_STRAP_PART).is_none() {
            parts.insert(
                0,
                OptionView {
                    value: String::new(),
                    label: format!("New part: “{NEW_STRAP_PART}”"),
                    selected: fields.part.is_empty(),
                },
            );
        }
        StrapStartView {
            widths: StrapWidth::ALL
                .iter()
                .map(|w| OptionView {
                    value: w.key().into(),
                    label: w.label(),
                    selected: w.key() == fields.width,
                })
                .collect(),
            axes: key_options(&AXES, &fields.axis),
            length: fields.length,
            parts,
            errors,
            tray: tray(designs),
        }
    }
}

/// The "Start with a strap" form as sent.
struct StrapStartFields {
    width: String,
    axis: String,
    length: String,
    part: String,
}

/// What a re-shown editor page keeps from a failed form.
#[derive(Default)]
struct Kept {
    settings: Option<(SettingsFields, Vec<String>)>,
    parts: Option<(Vec<PartRow>, Vec<String>)>,
    pieces: Option<KeptPieces>,
    strap: Option<(StrapStartFields, Vec<String>)>,
    /// Why the template (a design in use) can't be deleted.
    delete: Vec<String>,
    /// A component just copied into a design: (its name, its address).
    copied: Option<(String, String)>,
}

/// The shapes form as sent, its problems, and (from Preview or a move,
/// when the rows are usable) the unsaved template to draw.
struct KeptPieces {
    rows: Vec<PieceRow>,
    /// The colors being tried (M5c), kept across a re-shown page.
    trial: Trial,
    /// The components section as sent (None: the form had none).
    components: Option<Vec<ComponentRow>>,
    errors: Vec<String>,
    unsaved: Option<Product>,
}

/// Where template `id`'s editor lives, and for a component design the strap
/// width it's drawn at. The same editor serves both; only the address and a
/// few labels differ.
async fn place_of(
    state: &AppState,
    id: TemplateId,
) -> Result<(String, Option<StrapWidth>), AppError> {
    Ok(match state.db.design_width(id).await? {
        Some(width) => (format!("/components/{}", id.0), Some(width)),
        None => (format!("/templates/{}", id.0), None),
    })
}

async fn edit_page(
    state: &AppState,
    id: TemplateId,
    status: StatusCode,
    kept: Kept,
) -> Result<Response, AppError> {
    let saved = state.db.get_template(id).await?;
    let template = &saved.item;
    let (base, design) = place_of(state, id).await?;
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

    let (piece_rows, component_rows, pieces_errors, unsaved, trial) = match kept.pieces {
        Some(k) => (k.rows, k.components, k.errors, k.unsaved, k.trial),
        None => (PieceRow::of(template), None, vec![], None, Trial::default()),
    };
    let drawn_components = component_rows.as_deref().map(row_of_each_component);
    let designs = state.db.list_custom_designs().await?;
    let build = template.build.as_ref().map(|b| {
        let rows = component_rows.unwrap_or_else(|| ComponentRow::of(b));
        BuildView::of(b, template, rows, &designs)
    });
    // What's drawn: the unsaved shapes if previewing, else the saved template.
    let live = match &unsaved {
        Some(changed) => LivePanel {
            unsaved: changed != template,
            errors: vec![],
            drawing: Some(Drawing::new(
                changed,
                &palettes,
                &row_of_each_piece(&piece_rows),
                drawn_components,
                design,
                &trial,
            )),
            colors: TryView::new(changed, &palettes, &trial, None),
        },
        None => LivePanel {
            unsaved: false,
            errors: vec![],
            drawing: Some(Drawing::new(
                template,
                &palettes,
                &(0..template.pieces.len()).collect::<Vec<_>>(),
                None,
                design,
                &trial,
            )),
            colors: TryView::new(template, &palettes, &trial, None),
        },
    };
    let pieces = piece_views(template, piece_rows);

    render(
        status,
        EditPage {
            id: id.0,
            name: template.name.clone(),
            draft: !template.problems(&palettes).is_empty(),
            live,
            strap_start: (template.build.is_none() && design.is_none())
                .then(|| StrapStartView::of(template, kept.strap, &designs)),
            design: design.map(|width| {
                StrapWidth::ALL
                    .iter()
                    .map(|w| OptionView {
                        value: w.key().into(),
                        label: w.label(),
                        selected: *w == width,
                    })
                    .collect()
            }),
            base,
            delete_errors: kept.delete,
            copied: kept.copied,
            own_shapes: design.is_some(),
            build,
            settings,
            settings_errors,
            part_count: parts.len(),
            parts,
            parts_errors,
            piece_count: pieces.len(),
            pieces,
            pieces_errors,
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
            Ok(()) => {
                let (base, _) = place_of(&state, id).await?;
                return Ok(Redirect::to(&base).into_response());
            }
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
                let (base, _) = place_of(&state, id).await?;
                return Ok(Redirect::to(&format!("{base}#parts")).into_response());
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

/// `POST /templates/{id}/shapes`: the whole drawing form, i.e. the
/// components (M4f; rows joined from their own section with `form=`, and a
/// tray button sends `add_component=keeper`) and the shapes table. Only the Save
/// buttons (`action=save`, also what Enter presses) save. Preview
/// (`action=preview`), "Add a shape" (`action=add`), a row's duplicate
/// button (`duplicate=3`), the arrows (`move=up:3`), the tray and a
/// component's "Copy into my own component" (`copy_component=4`) show the
/// page drawn from the unsaved rows instead.
///
/// Templates are built from components only (M4g-3): a template's old
/// shapes (from before components) can be changed or removed, never added
/// to; only a component design gets new shapes.
pub async fn shapes(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let id = TemplateId(id);
    let template = state.db.get_template(id).await?.item;
    let (base, design) = place_of(&state, id).await?;
    let trial = Trial::from_form(&pairs);
    let form = FormData::new(pairs);
    let mut rows = form.piece_rows();
    let action = form.text("action");
    let adds_shapes =
        action == "add" || !form.text("duplicate").is_empty() || rows.len() > template.pieces.len();
    if design.is_none() && adds_shapes {
        return Err(AppError::BadRequest); // the page never offers it
    }
    let mut components = form.component_rows();
    let designs = state.db.list_custom_designs().await?;
    if let Some(components) = &mut components {
        // The tray: `add_component=keeper`.
        add_component(&template, components, &form.text("add_component"), &designs);
    }
    // A row's "Copy into my own component": `copy_component=4`.
    let mut refused = Vec::new();
    let mut copied = None;
    if let (Some(components), Ok(row)) = (&components, form.text("copy_component").parse::<usize>())
    {
        match copy_component(&state, &template, components, row, &designs).await? {
            Ok(done) => copied = Some(done),
            Err(problems) => refused = problems,
        }
    }
    move_row(&mut rows, &form.text("move"));
    if let Ok(index) = form.text("duplicate").parse::<usize>() {
        duplicate_row(&mut rows, index);
    }
    if action == "add" {
        add_row(&template, &mut rows);
    }
    let save = action == "save";

    let (errors, unsaved) = match apply_drawing(&template, components.as_deref(), &rows, &designs) {
        Ok(changed) if save => match state.db.update_template(id, &changed).await {
            Ok(()) => {
                let at = if design.is_some() {
                    "shapes"
                } else {
                    "components"
                };
                return Ok(Redirect::to(&format!("{base}#{at}")).into_response());
            }
            Err(e) => (vec![form_problem(e)?], None),
        },
        Ok(_) if !refused.is_empty() => (refused, None),
        Ok(changed) => (vec![], Some(changed)),
        Err(errors) => (errors, None),
    };
    let status = if errors.is_empty() {
        StatusCode::OK
    } else {
        StatusCode::UNPROCESSABLE_ENTITY
    };
    let kept = Kept {
        pieces: Some(KeptPieces {
            rows,
            trial,
            components,
            errors,
            unsaved,
        }),
        copied,
        ..Kept::default()
    };
    edit_page(&state, id, status, kept).await
}

/// "Copy into my own component" (M4g-3): component row `row`, as the form
/// has it now, becomes a new component design ("Nameplate copy"), looking
/// exactly the same (see `designs::from_component`). The template itself
/// isn't changed: the copy appears in the tray, to change and then use.
/// Returns the new design's name and address, or why it can't be copied.
async fn copy_component(
    state: &AppState,
    template: &Product,
    rows: &[ComponentRow],
    row: usize,
    designs: &[CustomDesign],
) -> Result<Result<(String, String), Vec<String>>, AppError> {
    let applied = match apply_components(template, rows, designs) {
        Ok(applied) => applied,
        Err(problems) => return Ok(Err(problems)),
    };
    let Some(drawn) = row_of_each_component(rows).iter().position(|&r| r == row) else {
        return Ok(Err(vec![
            "That component is ticked for removal, so there's nothing to copy.".into(),
        ]));
    };
    let label = rows[row].label.trim();
    let name = free_name(state, &format!("{label} copy")).await?;
    let Some((drawing, width)) = designs::from_component(&applied, drawn, &name) else {
        return Ok(Err(vec![
            "The strap can't be copied: everything else sits on it.".into(),
        ]));
    };
    let id = state.db.create_design(&drawing, width).await?;
    Ok(Ok((name, format!("/components/{}", id.0))))
}

/// `wanted`, or "wanted 2", "wanted 3"… whichever no template or component
/// is called yet (they share one set of names).
async fn free_name(state: &AppState, wanted: &str) -> Result<String, AppError> {
    let mut taken: Vec<String> = state
        .db
        .list_templates()
        .await?
        .into_iter()
        .map(|t| t.item.name)
        .collect();
    taken.extend(
        state
            .db
            .list_designs()
            .await?
            .into_iter()
            .map(|(t, _)| t.item.name),
    );
    let free = |name: &str| !taken.iter().any(|t| same_name(t, name));
    if free(wanted) {
        return Ok(wanted.to_string());
    }
    Ok((2..)
        .map(|n| format!("{wanted} {n}"))
        .find(|name| free(name))
        .expect("some number is free"))
}

/// `POST /templates/{id}/shapes/preview`: the live preview. Takes the shapes
/// form as it is right now and answers with the right-hand panel drawn from
/// it, never saving. When the rows can't be drawn yet (a box emptied while
/// typing) it sends only the reasons, so the page keeps its last drawing
/// instead of flickering back to the saved one.
pub async fn shapes_preview(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let template = state.db.get_template(TemplateId(id)).await?.item;
    let (_, design) = place_of(&state, TemplateId(id)).await?;
    let palettes = all_palettes(&state).await?;
    let trial = Trial::from_form(&pairs);
    let form = FormData::new(pairs);
    let rows = form.piece_rows();
    let components = form.component_rows();
    let designs = state.db.list_custom_designs().await?;
    let drawn = apply_drawing(&template, components.as_deref(), &rows, &designs);
    // Trying colors (M5c): the script sends what was tapped, once.
    let shown = drawn.as_ref().unwrap_or(&template);
    let (trial, message) = try_colors(trial, &form, shown, &palettes);
    let panel = match drawn {
        Ok(changed) => LivePanel {
            unsaved: changed != template,
            errors: vec![],
            drawing: Some(Drawing::new(
                &changed,
                &palettes,
                &row_of_each_piece(&rows),
                components.as_deref().map(row_of_each_component),
                design,
                &trial,
            )),
            colors: TryView::new(&changed, &palettes, &trial, message),
        },
        Err(errors) => LivePanel {
            unsaved: true,
            errors,
            drawing: None,
            colors: TryView::new(&template, &palettes, &trial, message),
        },
    };
    render(StatusCode::OK, panel)
}

/// Apply what the editor's script sent for trying colors: a color tapped
/// (`try_pick_palette` + `try_pick`), the color put down (`try_drop`), or
/// a part tapped (`try_tap`). The same rules and words as the customer
/// page (`Trial`); returns the new state and why a tap didn't paint.
fn try_colors(
    trial: Trial,
    form: &FormData,
    template: &Product,
    palettes: &[Palette],
) -> (Trial, Option<String>) {
    let (palette, color) = (form.text("try_pick_palette"), form.text("try_pick"));
    if !palette.is_empty() && !color.is_empty() {
        return (trial.pick(&palette, &color), None);
    }
    if form.checked("try_drop") {
        return (trial.put_down(), None);
    }
    let part = form.text("try_tap");
    if part.is_empty() {
        return (trial, None);
    }
    match trial.tap(template, palettes, &part) {
        Ok(next) => (next, None),
        Err(message) => (trial, Some(message)),
    }
}

/// `POST /templates/{id}/width`: a built template at another strap width.
/// Every component redraws to fit; nothing else moves (see
/// `components::change_width`). Only the page's own select sends this, so
/// anything else is refused plainly.
pub async fn width(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let id = TemplateId(id);
    let template = state.db.get_template(id).await?.item;
    let width = StrapWidth::from_key(&FormData::new(pairs).text("strap_width"))
        .ok_or(AppError::BadRequest)?;
    if template.build.is_none() {
        return Err(AppError::BadRequest);
    }
    let changed = components::change_width(&template, width);
    state.db.update_template(id, &changed).await?;
    Ok(Redirect::to(&format!("/templates/{}#components", id.0)).into_response())
}

/// `POST /templates/{id}/strap`: give a template without components (blank,
/// or drawn by hand) a strap, so the component tray can add the rest. Saved
/// at once, like the width (see `components::start_build`). Its tray
/// buttons (`add_component=keeper`) start the strap and add that component
/// in one go, so the tray works on every template.
pub async fn start_strap(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let id = TemplateId(id);
    let template = state.db.get_template(id).await?.item;
    let form = FormData::new(pairs);
    let fields = StrapStartFields {
        width: form.text("strap_width"),
        axis: form.text("axis"),
        length: form.text("length"),
        part: form.text("part"),
    };
    // The selects only offer valid choices: anything else isn't from the page.
    let (Some(width), Some(axis)) = (StrapWidth::from_key(&fields.width), axis_of(&fields.axis))
    else {
        return Err(AppError::BadRequest);
    };
    // Already built, or a component design (which never has a strap).
    if template.build.is_some() || state.db.design_width(id).await?.is_some() {
        return Err(AppError::BadRequest);
    }
    let errors = match size(&fields.length, "strap length") {
        Ok(length) => {
            let palettes = all_palettes(&state).await?;
            let names: Vec<&str> = palettes.iter().map(|p| p.name.as_str()).collect();
            let (strap_palette, _) = default_palettes(&names);
            let part = if fields.part.is_empty() {
                NEW_STRAP_PART
            } else {
                fields.part.as_str()
            };
            let mut changed =
                components::start_build(&template, width, axis, length, part, &strap_palette);
            let mut anchor = "components".to_string();
            let kind = form.text("add_component");
            if !kind.is_empty() {
                let build = changed.build.as_ref().expect("start_build made one");
                let mut rows = ComponentRow::of(build);
                let designs = state.db.list_custom_designs().await?;
                let index = add_component(&changed, &mut rows, &kind, &designs)
                    .ok_or(AppError::BadRequest)?;
                // A ready-made row on a fresh strap always applies.
                changed = crate::component_rows::apply_components(&changed, &rows, &designs)
                    .map_err(|e| AppError::Internal(e.join(" ")))?;
                anchor = format!("comp-{index}");
            }
            match state.db.update_template(id, &changed).await {
                Ok(()) => {
                    return Ok(
                        Redirect::to(&format!("/templates/{}#{anchor}", id.0)).into_response()
                    );
                }
                Err(e) => vec![form_problem(e)?],
            }
        }
        Err(e) => vec![e],
    };
    let kept = Kept {
        strap: Some((fields, errors)),
        ..Kept::default()
    };
    edit_page(&state, id, StatusCode::UNPROCESSABLE_ENTITY, kept).await
}

pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let id = TemplateId(id);
    let (_, design) = place_of(&state, id).await?;
    if design.is_some() {
        let users = state.db.templates_using_design(id).await?;
        if !users.is_empty() {
            let message = format!(
                "This component can't be deleted while these templates use it: {}. \
                 Remove it from them first.",
                users.join(", ")
            );
            let kept = Kept {
                delete: vec![message],
                ..Kept::default()
            };
            return edit_page(&state, id, StatusCode::CONFLICT, kept).await;
        }
    }
    state.db.delete_template(id).await?;
    let list = if design.is_some() {
        "/components"
    } else {
        "/templates"
    };
    Ok(Redirect::to(list).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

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
