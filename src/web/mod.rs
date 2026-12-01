//! The web app: an Axum server that renders HTML pages.
//!
//! Design notes (the same as Munchiko Calendar's web layer):
//! - Pages are rendered on the server with Askama templates (`templates/`).
//!   Askama compiles each template into Rust, so a typo in a template is a
//!   build error, not a broken page.
//! - Handlers stay thin: load from the [`Repository`], call the pure core
//!   (`models`, `render`), and hand the template ready-made values. Form
//!   reading that deserves tests lives in [`forms`].
//! - Stylesheets are compiled into the binary with `include_str!`, so the app
//!   is a single file that needs no internet connection.
//! - No login: the server listens on 127.0.0.1, so only this computer can
//!   reach it. Forms are still protected from other websites (see
//!   [`reject_cross_site`]), because a page you visit can make your own
//!   browser send requests to localhost.
//! - Every page works without JavaScript: the color picker is the browser's
//!   own `<input type="color">`, which always sends a `#rrggbb` value, and
//!   photo uploads and "use this color" are plain forms. The one script,
//!   `static/editor.js` (M4c), adds a live preview to the template editor;
//!   it holds no rules, it sends the form to a Rust endpoint and shows the
//!   HTML that comes back.

mod designs;
pub mod forms;
mod palettes;
mod photos;
mod templates;
mod trying;

#[cfg(test)]
mod tests;

use askama::Template;
use axum::Router;
use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};

use crate::db::{DbError, Repository};
use crate::photos::PhotoStore;
use crate::photos::convert::PhotoConverter;

/// Everything a handler needs. Axum hands each handler a clone; the
/// repository's connection pool is shared between clones.
#[derive(Clone)]
pub struct AppState {
    pub db: Repository,
    /// The folder uploaded photos are kept in.
    pub photos: PhotoStore,
    /// How HEIC/AVIF uploads are converted. `new` starts with none; `main`
    /// picks the system's (so tests behave the same on every computer).
    pub converter: PhotoConverter,
}

impl AppState {
    pub fn new(db: Repository, photos: PhotoStore) -> Self {
        Self {
            db,
            photos,
            converter: PhotoConverter::Unavailable,
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(templates::home))
        .route("/templates", get(templates::list).post(templates::create))
        .route("/templates/new", get(templates::new_form))
        .route("/templates/{id}", get(templates::edit))
        .route("/templates/{id}/settings", post(templates::settings))
        .route("/templates/{id}/parts", post(templates::parts))
        .route("/templates/{id}/shapes", post(templates::shapes))
        .route("/templates/{id}/width", post(templates::width))
        .route("/templates/{id}/strap", post(templates::start_strap))
        .route(
            "/templates/{id}/shapes/preview",
            post(templates::shapes_preview),
        )
        .route("/templates/{id}/delete", post(templates::delete))
        // The customer view (M5): read-only, its own layout.
        .route("/try", get(trying::list))
        .route("/try/{id}", get(trying::show))
        // Component designs (M4g): the template editor in design mode.
        .route("/components", get(designs::list).post(designs::create))
        .route("/components/{id}", get(templates::edit))
        .route("/components/{id}/settings", post(templates::settings))
        .route("/components/{id}/parts", post(templates::parts))
        .route("/components/{id}/shapes", post(templates::shapes))
        .route(
            "/components/{id}/shapes/preview",
            post(templates::shapes_preview),
        )
        .route("/components/{id}/width", post(designs::width))
        .route("/components/{id}/delete", post(templates::delete))
        .route("/palettes", get(palettes::list).post(palettes::create))
        .route("/palettes/{id}", get(palettes::show))
        .route("/palettes/{id}/rename", post(palettes::rename))
        .route("/palettes/{id}/delete", post(palettes::delete))
        .route("/palettes/{id}/colors", post(palettes::add_color))
        .route(
            "/colors/{id}",
            get(palettes::edit_color).post(palettes::update_color),
        )
        .route("/colors/{id}/delete", post(palettes::delete_color))
        // Only the upload route takes big bodies; every other route keeps
        // axum's 2 MB default.
        .route(
            "/colors/{id}/photo",
            post(photos::upload).layer(DefaultBodyLimit::max(photos::MAX_UPLOAD_BYTES)),
        )
        .route("/colors/{id}/photo/delete", post(photos::delete))
        .route("/colors/{id}/shade", post(photos::set_shade))
        .route("/photos/{id}", get(photos::serve))
        .route("/photos/{id}/thumb", get(photos::serve_thumbnail))
        .route("/static/pico.min.css", get(pico_css))
        .route("/static/style.css", get(style_css))
        .route("/static/editor.js", get(editor_js))
        .route("/static/try.js", get(try_js))
        .fallback(not_found)
        .layer(middleware::from_fn(reject_cross_site))
        .with_state(state)
}

/// Refuse form submissions that come from another website.
///
/// This defends against "cross-site request forgery": a page on some other
/// site could contain a hidden form that posts to http://127.0.0.1:3001 and
/// deletes your palettes, and your browser would happily send it. Browsers
/// label every request with where it came from (`Sec-Fetch-Site`, and
/// `Origin` on form posts), so we only accept changes from our own pages.
/// Reading pages (GET) is always allowed.
async fn reject_cross_site(request: Request, next: Next) -> Response {
    if request.method() != Method::GET
        && request.method() != Method::HEAD
        && is_cross_site(request.headers())
    {
        return (
            StatusCode::FORBIDDEN,
            "Forms can only be submitted from the visualizer's own pages.",
        )
            .into_response();
    }
    next.run(request).await
}

fn is_cross_site(headers: &HeaderMap) -> bool {
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &header::HeaderValue| v.to_str().ok())
    };
    // "same-origin" is our own page; "none" means typed in or bookmarked.
    if let Some(site) = text(header::HeaderName::from_static("sec-fetch-site")) {
        return site != "same-origin" && site != "none";
    }
    // Older browsers: compare the Origin header ("http://127.0.0.1:3001")
    // with the address the request was sent to ("127.0.0.1:3001").
    match (text(header::ORIGIN), text(header::HOST)) {
        (Some(origin), Some(host)) => origin.split_once("://").map(|(_, rest)| rest) != Some(host),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// What a handler can fail with. Turning it into a response (below) is the
/// one place that decides which status code and page the browser gets.
/// (Mistakes in a form aren't errors: the form is shown again instead.)
#[derive(Debug)]
pub enum AppError {
    NotFound,
    /// A request no page of ours would send (e.g. a malformed color).
    BadRequest,
    Internal(String),
}

impl From<DbError> for AppError {
    fn from(e: DbError) -> Self {
        match e {
            DbError::NotFound { .. } => AppError::NotFound,
            other => AppError::Internal(other.to_string()),
        }
    }
}

impl From<askama::Error> for AppError {
    fn from(e: askama::Error) -> Self {
        AppError::Internal(format!("template error: {e}"))
    }
}

#[derive(Template)]
#[template(path = "error.html")]
struct ErrorPage {
    heading: &'static str,
    message: &'static str,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, page) = match self {
            AppError::NotFound => (
                StatusCode::NOT_FOUND,
                ErrorPage {
                    heading: "Not found",
                    message: "There's nothing at this address.",
                },
            ),
            AppError::BadRequest => (
                StatusCode::BAD_REQUEST,
                ErrorPage {
                    heading: "That didn't work",
                    message: "The request had a value the app doesn't understand.",
                },
            ),
            AppError::Internal(detail) => {
                // The details go to the server log, not to the browser.
                eprintln!("internal error: {detail}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorPage {
                        heading: "Something went wrong",
                        message: "The error has been logged in the terminal running the app.",
                    },
                )
            }
        };
        match page.render() {
            Ok(html) => (status, Html(html)).into_response(),
            Err(_) => (status, page.heading).into_response(),
        }
    }
}

async fn not_found() -> AppError {
    AppError::NotFound
}

/// Render a template into an HTML response with this status.
fn render(status: StatusCode, page: impl Template) -> Result<Response, AppError> {
    Ok((status, Html(page.render()?)).into_response())
}

// ---------------------------------------------------------------------------
// Stylesheets and the editor script
// ---------------------------------------------------------------------------

const PICO_CSS: &str = include_str!("../../static/pico.min.css");
const STYLE_CSS: &str = include_str!("../../static/style.css");
const EDITOR_JS: &str = include_str!("../../static/editor.js");
const TRY_JS: &str = include_str!("../../static/try.js");

/// The customer view's small script (M5b).
async fn try_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        TRY_JS,
    )
}

async fn editor_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        EDITOR_JS,
    )
}

async fn pico_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        PICO_CSS,
    )
}

async fn style_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        STYLE_CSS,
    )
}
