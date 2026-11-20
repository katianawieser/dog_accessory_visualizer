//! Photos of a color's real material (M3b): upload, show, remove, and use a
//! color found in the photo.
//!
//! `prepare`, `on_cpu`, `image_response` and the serving handlers are
//! adapted from Munchiko Calendar's `src/web/photos.rs` (commit 8d76435).
//! That file handles many photos for four kinds of owner, so it isn't copied
//! whole; only these pieces, simplified for one photo per swatch. The upload
//! checks themselves are the copied `crate::photos`.
//!
//! The flow, all without JavaScript:
//! 1. The color's edit page has a file input; choosing a photo and pressing
//!    Upload sends it (multipart form) to `POST /colors/{id}/photo`.
//! 2. The upload is recognised by its first bytes, converted if browsers
//!    can't show it (HEIC, AVIF, BMP, TIFF), decoded once to prove it's a
//!    real image, and thumbnailed. Then it's saved: the record first (it
//!    assigns the id), then the files.
//! 3. The edit page shows the photo and the main colors in its middle
//!    (`crate::material`), each as a button. Pressing one sends its hex to
//!    `POST /colors/{id}/shade`, which sets the swatch's color.

use axum::Form;
use axum::body::Bytes;
use axum::extract::{Multipart, Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};

use super::forms::FormData;
use super::palettes::color_page_with_photo_problem;
use super::{AppError, AppState};
use crate::models::{Hex, Photo, PhotoId, SwatchId};
use crate::photos::{self, Foreign, ImageType, MAX_PHOTO_BYTES, NotAPhoto, Upload, process};

/// The upload route's body limit: one photo plus the form around it.
pub const MAX_UPLOAD_BYTES: usize = MAX_PHOTO_BYTES + 1024 * 1024;

/// A colour found in a photo, ready for the page.
pub struct FoundColor {
    pub hex: String,
    /// "purple · 62%"
    pub label: String,
    /// It's already the swatch's color.
    pub current: bool,
}

/// An upload that's been checked and converted, ready to save.
struct Prepared {
    image_type: ImageType,
    bytes: Vec<u8>,
    thumbnail: Vec<u8>,
}

/// Recognise the upload, convert it if browsers can't show it, and make its
/// thumbnail. Decoding the whole image for the thumbnail also proves it's a
/// real, undamaged image and not just a file that starts like one.
/// (From Munchiko.)
async fn prepare(state: &AppState, upload: Bytes) -> Result<Prepared, NotAPhoto> {
    let (image_type, bytes) = match photos::detect(&upload)? {
        Upload::Ready(image_type) => (image_type, upload.to_vec()),
        Upload::Convert(format @ (Foreign::Heic | Foreign::Avif)) => (
            ImageType::Jpeg,
            state.converter.to_jpeg(format, &upload).await?,
        ),
        Upload::Convert(Foreign::Bmp | Foreign::Tiff) => (
            ImageType::Png,
            on_cpu(move || process::to_png(&upload)).await?,
        ),
    };
    let (bytes, thumbnail) = on_cpu(move || {
        let thumbnail = process::thumbnail(&bytes)?;
        Ok((bytes, thumbnail))
    })
    .await?;
    Ok(Prepared {
        image_type,
        bytes,
        thumbnail,
    })
}

/// Run slow image work on a thread meant for it, so the server keeps
/// answering other requests meanwhile. (From Munchiko.)
async fn on_cpu<T: Send + 'static>(
    work: impl FnOnce() -> image::ImageResult<T> + Send + 'static,
) -> Result<T, NotAPhoto> {
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(result)) => Ok(result),
        // The image couldn't be decoded, or decoding it crashed the thread.
        Ok(Err(_)) | Err(_) => Err(NotAPhoto::Unreadable),
    }
}

/// The `photo` field of the upload form; `Ok(None)` if no file was chosen.
async fn read_photo_field(
    multipart: &mut Multipart,
) -> Result<Option<Bytes>, (StatusCode, String)> {
    let too_big = || {
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            format!(
                "That photo is too big (the limit is {} MB). Try a smaller size when exporting it.",
                MAX_PHOTO_BYTES / (1024 * 1024)
            ),
        )
    };
    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() != Some("photo") {
            continue;
        }
        // Reading fails when the body is over the route's limit.
        let bytes = field.bytes().await.map_err(|_| too_big())?;
        if bytes.len() > MAX_PHOTO_BYTES {
            return Err(too_big());
        }
        // A file input with nothing chosen still sends an empty field.
        return Ok((!bytes.is_empty()).then_some(bytes));
    }
    Ok(None)
}

/// `POST /colors/{id}/photo`: save a photo of the material, replacing any.
pub async fn upload(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    mut multipart: Multipart,
) -> Result<Response, AppError> {
    let swatch = SwatchId(id);
    state.db.get_swatch(swatch).await?; // unknown color → 404

    let upload = match read_photo_field(&mut multipart).await {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            let problem = (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Choose a photo first.".to_string(),
            );
            return color_page_with_photo_problem(&state, swatch, problem).await;
        }
        Err(problem) => return color_page_with_photo_problem(&state, swatch, problem).await,
    };
    let prepared = match prepare(&state, upload).await {
        Ok(prepared) => prepared,
        Err(why) => {
            let problem = (StatusCode::UNPROCESSABLE_ENTITY, why.message());
            return color_page_with_photo_problem(&state, swatch, problem).await;
        }
    };

    // Record first (it assigns the id the files are named by), then files.
    let (photo, replaced) = state.db.replace_photo(swatch, prepared.image_type).await?;
    let saved = async {
        state.photos.save(&photo, &prepared.bytes).await?;
        state
            .photos
            .save_thumbnail(&photo, &prepared.thumbnail)
            .await
    };
    if let Err(e) = saved.await {
        state.photos.remove(&photo).await.ok();
        let _ = state.db.delete_photo(photo.id).await;
        return Err(AppError::Internal(format!(
            "saving photo {}: {e}",
            photo.id.0
        )));
    }
    if let Some(old) = replaced {
        remove_files(&state, &[old]).await;
    }
    Ok(Redirect::to(&format!("/colors/{id}#photo")).into_response())
}

/// `POST /colors/{id}/photo/delete`
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let swatch = SwatchId(id);
    if let Some(photo) = state.db.photo_of(swatch).await? {
        state.db.delete_photo(photo.id).await?;
        remove_files(&state, &[photo]).await;
    }
    Ok(Redirect::to(&format!("/colors/{id}#photo")).into_response())
}

/// Remove photo files after their records are gone. A file that can't be
/// removed is only logged: the record is already deleted, so at worst a
/// stray file is left in the photos folder.
pub async fn remove_files(state: &AppState, photos: &[Photo]) {
    for photo in photos {
        if let Err(e) = state.photos.remove(photo).await {
            eprintln!("couldn't remove the files of photo {}: {e}", photo.id.0);
        }
    }
}

/// `POST /colors/{id}/shade`: use a color found in the photo (or any hex)
/// as the swatch's color. Name and availability stay as they are.
pub async fn set_shade(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, AppError> {
    let swatch_id = SwatchId(id);
    let (_, mut swatch) = state.db.get_swatch(swatch_id).await?;
    // Only buttons on our own page send this, so a bad value is a crafted
    // request: refuse it plainly.
    let hex = Hex::parse(&FormData::new(pairs).text("hex")).map_err(|_| AppError::BadRequest)?;
    swatch.item.hex = hex;
    state.db.update_swatch(swatch_id, &swatch.item).await?;
    Ok(Redirect::to(&format!("/colors/{id}?shade=set#photo")).into_response())
}

/// The colors in the middle of a saved photo, for the edit page. Worked out
/// from the thumbnail each time the page is shown (fast: it's ≤400 px).
pub async fn found_colors(state: &AppState, photo: &Photo, current: &Hex) -> Vec<FoundColor> {
    let thumbnail = match state.photos.read_thumbnail(photo).await {
        Ok(jpeg) => jpeg,
        Err(e) => {
            eprintln!("colors of photo {}: {e}", photo.id.0);
            return Vec::new();
        }
    };
    let colors =
        on_cpu(move || process::decode(&thumbnail).map(|image| crate::material::colors(&image)))
            .await
            .unwrap_or_default();
    colors
        .iter()
        .map(|c| FoundColor {
            hex: c.hex(),
            label: format!("{} · {:.0}%", c.name, c.share * 100.0),
            current: c.hex() == current.as_str(),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Serving the images (from Munchiko)
// ---------------------------------------------------------------------------

fn image_response(mime: &'static str, bytes: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, mime),
            // Never let the browser guess a different type from the contents.
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            // A photo's id is never reused, so its image never changes.
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        bytes,
    )
        .into_response()
}

async fn read_original(state: &AppState, photo: &Photo) -> Result<Vec<u8>, AppError> {
    state
        .photos
        .read(photo)
        .await
        .map_err(|e| AppError::Internal(format!("reading photo {}: {e}", photo.id.0)))
}

/// `GET /photos/{id}`: the full photo.
pub async fn serve(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let photo = state.db.get_photo(PhotoId(id)).await?;
    let bytes = read_original(&state, &photo).await?;
    Ok(image_response(photo.image_type.mime(), bytes))
}

/// `GET /photos/{id}/thumb`: the small JPEG, or the original if it's missing.
pub async fn serve_thumbnail(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let photo = state.db.get_photo(PhotoId(id)).await?;
    match state.photos.read_thumbnail(&photo).await {
        Ok(jpeg) => Ok(image_response("image/jpeg", jpeg)),
        Err(_) => Ok(image_response(
            photo.image_type.mime(),
            read_original(&state, &photo).await?,
        )),
    }
}
