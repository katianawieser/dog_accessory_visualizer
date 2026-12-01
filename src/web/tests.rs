//! Web tests: build the whole app on an in-memory database with the example
//! data, send it requests directly (no real server or network), then check
//! the status, the redirect, the HTML and what was saved.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use tower::ServiceExt;

use super::{AppState, router};
use crate::db::Repository;
use crate::demo;
use crate::editing::{FIXED, PieceRow, add_row};
use crate::models::{Availability, Fill, PaletteId, SwatchId, Template as Product, TemplateId};
use crate::photos::PhotoStore;
use tempfile::TempDir;

/// The app on an in-memory database with the examples. Its photo folder
/// doesn't exist; tests that upload use [`setup_with_photos`].
async fn setup() -> (Router, Repository) {
    let db = Repository::in_memory().await.unwrap();
    demo::seed(&db).await.unwrap();
    // A template drawn shape by shape, for the shapes table (id HAND_DRAWN).
    db.create_template(&crate::fixtures::leash()).await.unwrap();
    let state = AppState::new(db.clone(), PhotoStore::new("/nonexistent/photos"));
    (router(state), db)
}

/// Like [`setup`], with a real (temporary) photo folder. Keep the returned
/// `TempDir` alive for the test: the folder is deleted when it's dropped.
async fn setup_with_photos() -> (Router, Repository, TempDir) {
    let db = Repository::in_memory().await.unwrap();
    demo::seed(&db).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::new(db.clone(), PhotoStore::new(dir.path()));
    (router(state), db, dir)
}

struct Reply {
    status: StatusCode,
    location: Option<String>,
    html: String,
}

async fn send(app: &Router, request: Request<Body>) -> Reply {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let location = response
        .headers()
        .get(header::LOCATION)
        .map(|v| v.to_str().unwrap().to_string());
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    Reply {
        status,
        location,
        html: String::from_utf8(bytes.to_vec()).unwrap(),
    }
}

async fn get(app: &Router, uri: &str) -> Reply {
    send(app, Request::get(uri).body(Body::empty()).unwrap()).await
}

/// A form post from one of our own pages.
async fn post(app: &Router, uri: &str, body: &str) -> Reply {
    post_with(app, uri, body, "same-origin").await
}

async fn post_with(app: &Router, uri: &str, body: &str, fetch_site: &str) -> Reply {
    let request = Request::post(uri)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header("sec-fetch-site", fetch_site)
        .body(Body::from(body.to_string()))
        .unwrap();
    send(app, request).await
}

/// Palettes are listed by name: 1 = Biothane, 2 = Hardware finish (seed order).
const BIOTHANE: PaletteId = PaletteId(1);
const HARDWARE: PaletteId = PaletteId(2);

#[tokio::test]
async fn home_goes_to_the_templates() {
    let (app, _) = setup().await;
    let reply = get(&app, "/").await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(reply.location.as_deref(), Some("/templates"));
}

#[tokio::test]
async fn templates_page_draws_every_template_with_example_colors() {
    let (app, _) = setup().await;
    let reply = get(&app, "/templates").await;
    assert_eq!(reply.status, StatusCode::OK);
    for name in demo::templates().iter().map(|t| t.name.clone()) {
        assert!(reply.html.contains(&name), "{name}");
    }
    // Real SVG, not escaped text, with tappable zones.
    // The examples, and the hand-drawn leash `setup` adds.
    assert_eq!(
        reply.html.matches("<svg ").count(),
        demo::templates().len() + 1
    );
    assert!(reply.html.contains(r#"data-zone="Hardware""#));
    // Parts sharing a palette take its colors in turn: Cherry, Tangerine...
    assert!(reply.html.contains(r##"fill="#c8323c""##), "Cherry strap");
    assert!(reply.html.contains(r##"fill="#f07a2a""##), "Tangerine tip");
    assert!(reply.html.contains("Silver"));
    assert!(!reply.html.contains("Draft"), "the examples are all ready");
    assert!(reply.html.contains(r#"href="/templates/1""#));
}

#[tokio::test]
async fn palettes_page_lists_colors_with_availability() {
    let (app, _) = setup().await;
    let reply = get(&app, "/palettes").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.html.contains("Biothane"));
    assert!(reply.html.contains("15 colors"));
    assert!(reply.html.contains("Limited stock"), "Berry");
    assert!(reply.html.contains("chip out-of-stock"), "Rose");
    assert!(
        reply.html.contains(
            "Used by Collar: classic buckle, Collar: two tone, Fi collar: classic buckle"
        )
    );
}

#[tokio::test]
async fn adding_a_palette_opens_it() {
    let (app, db) = setup().await;
    let reply = post(&app, "/palettes", "name=++Webbing+").await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(reply.location.as_deref(), Some("/palettes/3"));
    assert_eq!(
        db.get_palette(PaletteId(3)).await.unwrap().item.name,
        "Webbing"
    );

    let page = get(&app, "/palettes/3").await;
    assert!(page.html.contains("No colors yet"));
    assert!(page.html.contains("Delete palette"), "nothing uses it yet");
}

#[tokio::test]
async fn a_repeated_palette_name_is_shown_back_with_the_input() {
    let (app, _) = setup().await;
    let reply = post(&app, "/palettes", "name=BIOTHANE").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        reply
            .html
            .contains("There&#39;s already a palette called &#34;BIOTHANE&#34;.")
    );
    assert!(reply.html.contains(r#"value="BIOTHANE""#));
}

#[tokio::test]
async fn adding_a_color_saves_it_at_the_end() {
    let (app, db) = setup().await;
    let reply = post(
        &app,
        "/palettes/2/colors",
        "name=Rose+gold&hex=%23D8A39D&availability=limited",
    )
    .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(reply.location.as_deref(), Some("/palettes/2#add-color"));

    let added = db
        .list_swatches(HARDWARE)
        .await
        .unwrap()
        .pop()
        .unwrap()
        .item;
    assert_eq!(added.name, "Rose gold");
    assert_eq!(added.hex.as_str(), "#d8a39d");
    assert_eq!(added.availability, Availability::Limited);
}

#[tokio::test]
async fn a_bad_color_is_shown_back_with_every_problem() {
    let (app, db) = setup().await;
    let before = db.list_swatches(HARDWARE).await.unwrap().len();
    let reply = post(
        &app,
        "/palettes/2/colors",
        "name=&hex=shiny&availability=available",
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("Give the color a name."));
    assert!(reply.html.contains("isn&#39;t a color like #1f6f5c"));
    assert_eq!(db.list_swatches(HARDWARE).await.unwrap().len(), before);

    // Same name as an existing color in this palette.
    let reply = post(
        &app,
        "/palettes/2/colors",
        "name=brass&hex=%23000000&availability=available",
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        reply
            .html
            .contains("There&#39;s already a color called &#34;brass&#34;.")
    );
    assert!(reply.html.contains(r#"value="brass""#), "input kept");
}

#[tokio::test]
async fn editing_a_color() {
    let (app, db) = setup().await;
    let juniper = db.list_swatches(BIOTHANE).await.unwrap()[4].clone();
    assert_eq!(juniper.item.name, "Juniper");
    let href = format!("/colors/{}", juniper.id.0);

    let form = get(&app, &href).await;
    assert_eq!(form.status, StatusCode::OK);
    assert!(form.html.contains(r##"value="#2f6b5e""##));
    assert!(
        form.html.contains(r#"href="/palettes/1""#),
        "back to its palette"
    );

    let reply = post(
        &app,
        &href,
        "name=Juniper&hex=%23285c50&availability=out_of_stock",
    )
    .await;
    assert_eq!(reply.location.as_deref(), Some("/palettes/1"));
    let (_, saved) = db.get_swatch(juniper.id).await.unwrap();
    assert_eq!(saved.item.hex.as_str(), "#285c50");
    assert_eq!(saved.item.availability, Availability::OutOfStock);

    // Renaming it to a name another color has is refused, input kept.
    let reply = post(
        &app,
        &href,
        "name=Lilac&hex=%23285c50&availability=available",
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains(r#"value="Lilac""#));
}

#[tokio::test]
async fn deleting_a_color() {
    let (app, db) = setup().await;
    let black = db.list_swatches(HARDWARE).await.unwrap().pop().unwrap();
    let reply = post(&app, &format!("/colors/{}/delete", black.id.0), "").await;
    assert_eq!(reply.location.as_deref(), Some("/palettes/2"));
    assert_eq!(db.list_swatches(HARDWARE).await.unwrap().len(), 2);
    assert_eq!(
        get(&app, &format!("/colors/{}", black.id.0)).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_palette_in_use_explains_instead_of_deleting() {
    let (app, db) = setup().await;
    let page = get(&app, "/palettes/2").await;
    assert!(page.html.contains("Can't delete this palette yet"));
    assert!(!page.html.contains("Delete palette"));

    // A forced request is refused too.
    let reply = post(&app, "/palettes/2/delete", "").await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert!(db.get_palette(HARDWARE).await.is_ok());

    // An unused palette goes.
    post(&app, "/palettes", "name=Spare").await;
    let reply = post(&app, "/palettes/3/delete", "").await;
    assert_eq!(reply.location.as_deref(), Some("/palettes"));
    assert!(db.get_palette(PaletteId(3)).await.is_err());
}

#[tokio::test]
async fn renaming_a_palette() {
    let (app, db) = setup().await;
    let reply = post(&app, "/palettes/1/rename", "name=Biothane+classic").await;
    assert_eq!(reply.location.as_deref(), Some("/palettes/1"));
    assert_eq!(
        db.get_palette(BIOTHANE).await.unwrap().item.name,
        "Biothane classic"
    );
    // Templates follow, since zones store the palette's id.
    let list = get(&app, "/templates").await;
    assert!(!list.html.contains("Draft"));

    let reply = post(&app, "/palettes/1/rename", "name=+").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("Give the palette a name."));
}

#[tokio::test]
async fn names_are_escaped_in_pages() {
    let (app, _) = setup().await;
    post(
        &app,
        "/palettes",
        "name=%3Cscript%3Ealert(1)%3C%2Fscript%3E",
    )
    .await;
    let reply = get(&app, "/palettes").await;
    assert!(!reply.html.contains("<script>alert(1)"));
    assert!(reply.html.contains("&#60;script&#62;alert(1)"));
}

#[tokio::test]
async fn unknown_pages_and_ids_are_404() {
    let (app, _) = setup().await;
    assert_eq!(get(&app, "/nope").await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        get(&app, "/palettes/99").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(get(&app, "/colors/999").await.status, StatusCode::NOT_FOUND);
    let reply = post(
        &app,
        "/colors/999",
        "name=X&hex=%23000000&availability=available",
    )
    .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert!(reply.html.contains("Not found"));
}

#[tokio::test]
async fn forms_from_other_websites_are_refused() {
    let (app, db) = setup().await;
    let reply = post_with(&app, "/palettes/1/delete", "", "cross-site").await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let black = SwatchId(db.list_swatches(HARDWARE).await.unwrap()[2].id.0);
    let reply = post_with(
        &app,
        &format!("/colors/{}/delete", black.0),
        "",
        "cross-site",
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert!(db.get_swatch(black).await.is_ok());
}

#[tokio::test]
async fn stylesheets_are_served() {
    let (app, _) = setup().await;
    for path in ["/static/pico.min.css", "/static/style.css"] {
        let reply = get(&app, path).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        assert!(!reply.html.is_empty());
    }
}

// ---------------------------------------------------------------------------
// Photos of the material (M3b)
// ---------------------------------------------------------------------------

/// A PNG photo: a purple strip down the middle of a tan table.
fn strip_photo() -> Vec<u8> {
    use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
    let image = RgbImage::from_fn(200, 300, |x, _| {
        if (60..140).contains(&x) {
            Rgb([90, 40, 150])
        } else {
            Rgb([200, 170, 120])
        }
    });
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(image)
        .write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    bytes
}

/// Upload `file` as the `photo` field of a multipart form.
async fn upload(app: &Router, uri: &str, file: &[u8]) -> Reply {
    const BOUNDARY: &str = "----test-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"strip.png\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let request = Request::post(uri)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(body))
        .unwrap();
    send(app, request).await
}

/// Juniper, in the Biothane palette.
async fn juniper(db: &Repository) -> SwatchId {
    let swatch = db.list_swatches(BIOTHANE).await.unwrap().remove(4);
    assert_eq!(swatch.item.name, "Juniper");
    swatch.id
}

#[tokio::test]
async fn a_material_photo_offers_its_colors_and_one_click_uses_them() {
    let (app, db, dir) = setup_with_photos().await;
    let id = juniper(&db).await;
    let page = format!("/colors/{}", id.0);

    let reply = upload(&app, &format!("{page}/photo"), &strip_photo()).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(reply.location, Some(format!("{page}#photo")));
    let photo = db.photo_of(id).await.unwrap().expect("saved");
    assert!(dir.path().join(format!("{}.png", photo.id.0)).exists());
    assert!(
        dir.path()
            .join(format!("{}.thumb.jpg", photo.id.0))
            .exists()
    );

    // The page offers the strip's purple first (the table is mostly outside
    // the measured middle). JPEG thumbnails shift colors slightly, so check
    // the label rather than an exact hex.
    let html = get(&app, &page).await.html;
    assert!(html.contains(&format!(r#"src="/photos/{}/thumb""#, photo.id.0)));
    let purple_at = html.find("purple").expect("named purple");
    assert!(purple_at < html.find(" tan").unwrap_or(usize::MAX));

    // "Use this color" sets only the hex.
    let reply = post(&app, &format!("{page}/shade"), "hex=%235a2896").await;
    assert_eq!(reply.location, Some(format!("{page}?shade=set#photo")));
    let (_, saved) = db.get_swatch(id).await.unwrap();
    assert_eq!(saved.item.hex.as_str(), "#5a2896");
    assert_eq!(saved.item.name, "Juniper");
    assert!(
        get(&app, &format!("{page}?shade=set"))
            .await
            .html
            .contains("✓ Color set from the photo.")
    );

    // The palette page shows the thumbnail in the color's row.
    let palette = get(&app, "/palettes/1").await.html;
    assert!(palette.contains(&format!(r#"src="/photos/{}/thumb""#, photo.id.0)));
}

#[tokio::test]
async fn photos_are_served_with_safe_headers() {
    let (app, db, _dir) = setup_with_photos().await;
    let id = juniper(&db).await;
    upload(&app, &format!("/colors/{}/photo", id.0), &strip_photo()).await;
    let photo = db.photo_of(id).await.unwrap().unwrap();

    for (path, mime) in [
        (format!("/photos/{}", photo.id.0), "image/png"),
        (format!("/photos/{}/thumb", photo.id.0), "image/jpeg"),
    ] {
        let response = app
            .clone()
            .oneshot(Request::get(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()[header::CONTENT_TYPE], mime);
        assert_eq!(
            response.headers()[header::X_CONTENT_TYPE_OPTIONS],
            "nosniff"
        );
    }
    assert_eq!(get(&app, "/photos/999").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_new_photo_replaces_the_old_one_and_its_files() {
    let (app, db, dir) = setup_with_photos().await;
    let id = juniper(&db).await;
    let uri = format!("/colors/{}/photo", id.0);
    upload(&app, &uri, &strip_photo()).await;
    let first = db.photo_of(id).await.unwrap().unwrap();
    upload(&app, &uri, &strip_photo()).await;
    let second = db.photo_of(id).await.unwrap().unwrap();

    assert_ne!(first.id, second.id);
    assert!(
        !dir.path().join(format!("{}.png", first.id.0)).exists(),
        "old file removed"
    );
    assert!(dir.path().join(format!("{}.png", second.id.0)).exists());

    // Remove it altogether.
    let reply = post(&app, &format!("{uri}/delete"), "").await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(db.photo_of(id).await.unwrap(), None);
    assert!(!dir.path().join(format!("{}.png", second.id.0)).exists());
}

#[tokio::test]
async fn unusable_uploads_are_explained_on_the_page() {
    let (app, db, _dir) = setup_with_photos().await;
    let id = juniper(&db).await;
    let uri = format!("/colors/{}/photo", id.0);

    let reply = upload(&app, &uri, b"").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("Choose a photo first."));

    let reply = upload(&app, &uri, b"%PDF-1.7 not a photo").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("isn&#39;t a photo the app can use"));

    // A PNG header with nothing after it: recognised, but can't be decoded.
    let reply = upload(&app, &uri, b"\x89PNG\r\n\x1a\nbroken").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("couldn&#39;t be read"));

    // HEIC with no converter (tests never use the system's).
    let heic = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic";
    let reply = upload(&app, &uri, heic).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("export it as JPEG first"));

    assert_eq!(db.photo_of(id).await.unwrap(), None, "nothing was saved");
}

#[tokio::test]
async fn deleting_a_color_or_palette_removes_photo_files() {
    let (app, db, dir) = setup_with_photos().await;
    post(&app, "/palettes", "name=Spare").await;
    post(
        &app,
        "/palettes/3/colors",
        "name=A&hex=%23111111&availability=available",
    )
    .await;
    post(
        &app,
        "/palettes/3/colors",
        "name=B&hex=%23222222&availability=available",
    )
    .await;
    let swatches = db.list_swatches(PaletteId(3)).await.unwrap();
    for s in &swatches {
        upload(&app, &format!("/colors/{}/photo", s.id.0), &strip_photo()).await;
    }
    let files = || std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(files(), 4, "two photos + two thumbnails");

    post(&app, &format!("/colors/{}/delete", swatches[0].id.0), "").await;
    assert_eq!(files(), 2);
    post(&app, "/palettes/3/delete", "").await;
    assert_eq!(files(), 0);
}

#[tokio::test]
async fn a_malformed_shade_is_refused() {
    let (app, db) = setup().await;
    let id = juniper(&db).await;
    let reply = post(&app, &format!("/colors/{}/shade", id.0), "hex=purple").await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    let reply = post(&app, "/colors/999/shade", "hex=%23000000").await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// Template pages (M4a)
// ---------------------------------------------------------------------------

/// Template ids follow the seed order: the six built examples (leash single
/// 1, leash two tone 2, …), then the hand-drawn leash `setup` adds.
const LEASH_TWO_TONE: i64 = 2;
/// The hand-drawn leash (`fixtures::leash`): 7 shapes, Strap/Tip/Hardware.
const HAND_DRAWN: i64 = 7;
/// The first id a new template gets.
const NEXT_ID: i64 = 8;

#[tokio::test]
async fn a_new_template_from_each_starter() {
    let (app, db) = setup().await;
    let form = |start: &str, name: &str| {
        format!(
            "name={name}&start={start}&copy_of=&strap_palette=Biothane\
             &hardware_palette=Hardware+finish&strap_width=5/8&width=240&height=640"
        )
    };

    let reply = post(&app, "/templates", &form("collar-two-tone", "Wide+collar")).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(reply.location, Some(format!("/templates/{NEXT_ID}")));
    let collar = db.get_template(TemplateId(NEXT_ID)).await.unwrap().item;
    assert_eq!(collar.name, "Wide collar");
    assert_eq!(collar.zones.len(), 4);
    assert!(
        get(&app, &format!("/templates/{NEXT_ID}"))
            .await
            .html
            .contains("✓ Ready")
    );

    // Blank: its own size, no parts, so it's a draft.
    let reply = post(
        &app,
        "/templates",
        "name=Harness&start=blank&width=500&height=300",
    )
    .await;
    assert_eq!(reply.location, Some(format!("/templates/{}", NEXT_ID + 1)));
    let blank = db.get_template(TemplateId(NEXT_ID + 1)).await.unwrap().item;
    assert_eq!(
        (blank.width, blank.height, blank.pieces.len()),
        (500, 300, 0)
    );
    let page = get(&app, &format!("/templates/{}", NEXT_ID + 1)).await.html;
    assert!(page.contains("To fix before customers can use it"));
    assert!(page.contains("Add at least one part the customer can color."));
    assert!(
        get(&app, "/templates")
            .await
            .html
            .contains("Draft · 1 to fix")
    );
}

#[tokio::test]
async fn a_new_template_as_a_copy() {
    let (app, db) = setup().await;
    // The editor's Duplicate link pre-selects the copy.
    let form = get(&app, &format!("/templates/new?from={LEASH_TWO_TONE}"))
        .await
        .html;
    assert!(form.contains(r#"value="copy" checked"#));
    assert!(form.contains(&format!(r#"<option value="{LEASH_TWO_TONE}" selected>"#)));

    let reply = post(
        &app,
        "/templates",
        &format!("name=Leash+v2&start=copy&copy_of={LEASH_TWO_TONE}"),
    )
    .await;
    let id = reply
        .location
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let copy = db.get_template(TemplateId(id)).await.unwrap().item;
    let original = db
        .get_template(TemplateId(LEASH_TWO_TONE))
        .await
        .unwrap()
        .item;
    assert_eq!(
        copy,
        Product {
            name: "Leash v2".into(),
            ..original
        }
    );
}

#[tokio::test]
async fn new_template_mistakes_are_shown_back() {
    let (app, _) = setup().await;
    let reply = post(&app, "/templates", "name=&start=copy&copy_of=").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("Give the template a name."));
    assert!(reply.html.contains("Choose a template to copy."));

    let reply = post(&app, "/templates", "name=X&start=blank&width=0&height=tall").await;
    assert!(
        reply
            .html
            .contains("The width must be a whole number from 1 to 5000.")
    );
    assert!(
        reply
            .html
            .contains("The height must be a whole number from 1 to 5000.")
    );
    assert!(reply.html.contains(r#"value="tall""#), "input kept");

    let reply = post(
        &app,
        "/templates",
        "name=leash:+TWO+tone&start=blank&width=10&height=10",
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        reply
            .html
            .contains("There&#39;s already a template or component called")
    );
}

#[tokio::test]
async fn editing_name_and_canvas() {
    let (app, db) = setup().await;
    let uri = format!("/templates/{LEASH_TWO_TONE}/settings");
    let reply = post(
        &app,
        &uri,
        "name=Leash+%E2%80%93+two+tone&width=300&height=700",
    )
    .await;
    assert_eq!(reply.location, Some(format!("/templates/{LEASH_TWO_TONE}")));
    let t = db
        .get_template(TemplateId(LEASH_TWO_TONE))
        .await
        .unwrap()
        .item;
    assert_eq!(
        (t.name.as_str(), t.width, t.height),
        ("Leash – two tone", 300, 700)
    );
    assert_eq!(t.build, demo::templates()[1].build, "components untouched");

    // Shrinking the canvas below the shapes is allowed, and listed.
    post(&app, &uri, "name=Leash&width=30&height=700").await;
    let page = get(&app, &format!("/templates/{LEASH_TWO_TONE}"))
        .await
        .html;
    assert!(page.contains("goes past the edge of the canvas"));

    let reply = post(&app, &uri, "name=+&width=-1&height=700").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("Give the template a name."));
    assert!(reply.html.contains("The width must be"));
}

#[tokio::test]
async fn editing_parts() {
    let (app, db) = setup().await;
    let uri = format!("/templates/{LEASH_TWO_TONE}/parts");
    // Rename Tip → Overlay, move Hardware to the Biothane palette, add Handle.
    let form = "part_count=4\
        &part_original_0=Strap&part_name_0=Strap&part_palette_0=Biothane\
        &part_original_1=Tip&part_name_1=Overlay&part_palette_1=Biothane\
        &part_original_2=Hardware&part_name_2=Hardware&part_palette_2=Biothane\
        &part_original_3=&part_name_3=Handle&part_palette_3=Biothane";
    let reply = post(&app, &uri, form).await;
    assert_eq!(
        reply.location,
        Some(format!("/templates/{LEASH_TWO_TONE}#parts"))
    );
    let t = db
        .get_template(TemplateId(LEASH_TWO_TONE))
        .await
        .unwrap()
        .item;
    let zones: Vec<_> = t
        .zones
        .iter()
        .map(|z| (z.name.as_str(), z.palette.as_str()))
        .collect();
    assert_eq!(
        zones,
        [
            ("Strap", "Biothane"),
            ("Overlay", "Biothane"),
            ("Hardware", "Biothane"),
            ("Handle", "Biothane")
        ]
    );
    // The rename followed into the components (the tip overlay).
    assert!(
        t.drawn_pieces()
            .iter()
            .any(|p| p.fill == Fill::Zone("Overlay".into()))
    );
    let page = get(&app, &format!("/templates/{LEASH_TWO_TONE}"))
        .await
        .html;
    assert!(
        page.contains("No shape uses the part"),
        "Handle has no shapes yet"
    );

    // Removing a part that shapes use is refused, naming them.
    let form = "part_count=1&part_original_0=Strap&part_name_0=Strap&part_palette_0=Biothane&part_remove_0=on";
    let reply = post(&app, &uri, form).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("these use it: Strap"));
}

#[tokio::test]
async fn deleting_a_template() {
    let (app, db) = setup().await;
    let reply = post(&app, &format!("/templates/{LEASH_TWO_TONE}/delete"), "").await;
    assert_eq!(reply.location.as_deref(), Some("/templates"));
    assert!(db.get_template(TemplateId(LEASH_TWO_TONE)).await.is_err());
    assert_eq!(
        get(&app, &format!("/templates/{LEASH_TWO_TONE}"))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

// --- Shapes (M4b) ---

/// Percent-encode a form value (enough for these tests: `#`, spaces, `:`).
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The shapes form as the page would send it, followed by `extra`.
fn shapes_form(rows: &[PieceRow], extra: &str) -> String {
    let mut form = format!("piece_count={}", rows.len());
    for (i, r) in rows.iter().enumerate() {
        for (name, value) in [
            ("label", &r.label),
            ("shape", &r.shape),
            ("x", &r.x),
            ("y", &r.y),
            ("w", &r.w),
            ("h", &r.h),
            ("r", &r.r),
            ("side", &r.side),
            ("fill", &r.fill),
            ("hex", &r.hex),
            ("ring", &r.ring),
        ] {
            form += &format!("&piece_{name}_{i}={}", encode(value));
        }
        if r.remove {
            form += &format!("&piece_remove_{i}=on");
        }
    }
    form + extra
}

async fn two_tone(db: &Repository) -> Product {
    db.get_template(TemplateId(HAND_DRAWN)).await.unwrap().item
}

/// The hand-drawn leash as a component design (shapes live in designs since
/// M4g-3): its id (`NEXT_ID`) and drawing.
async fn drawn_design(db: &Repository) -> (TemplateId, Product) {
    let mut drawing = crate::fixtures::leash();
    drawing.name = "Drawn".into();
    let id = db
        .create_design(&drawing, crate::components::StrapWidth::W5_8)
        .await
        .unwrap();
    (id, drawing)
}

#[tokio::test]
async fn the_editor_shows_every_shape_as_a_row() {
    let (app, db) = setup().await;
    let t = two_tone(&db).await;
    let page = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    for (i, piece) in t.pieces.iter().enumerate() {
        assert!(page.contains(&format!(
            "name=\"piece_label_{i}\" value=\"{}\"",
            piece.label
        )));
    }
    let n = t.pieces.len();
    assert!(page.contains(&format!("name=\"piece_count\" value=\"{n}\"")));
    // A template's old shapes can be changed, not added to (M4g-3)…
    assert!(page.contains("Old shapes"));
    assert!(!page.contains("+ Add a shape") && !page.contains("⧉"));
    // …a component design's can.
    let (design, _) = drawn_design(&db).await;
    let page = get(&app, &format!("/components/{}", design.0)).await.html;
    assert!(page.contains("+ Add a shape") && page.contains("⧉"));
    // The first can't move up, the last can't move down.
    assert!(!page.contains("value=\"up:0\""));
    assert!(page.contains("value=\"down:0\""));
    assert!(!page.contains(&format!("value=\"down:{}\"", n - 1)));
}

#[tokio::test]
async fn saving_shapes() {
    let (app, db) = setup().await;
    let (id, t) = drawn_design(&db).await;
    let mut rows = PieceRow::of(&t);
    rows[0].remove = true; // the clip
    rows[1].fill = FIXED.into(); // the swivel: fixed red
    rows[1].hex = "#CC0000".into();
    let added = add_row(&t, &mut rows);
    rows[added].label = "Keeper".into();

    // A template refuses new shapes (the page never offers it)…
    let template = format!("/templates/{HAND_DRAWN}/shapes");
    let reply = post(&app, &template, &shapes_form(&rows, "&action=save")).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);

    // …a design takes them.
    let uri = format!("/components/{}/shapes", id.0);
    let reply = post(&app, &uri, &shapes_form(&rows, "&action=save")).await;
    assert_eq!(reply.location, Some(format!("/components/{}#shapes", id.0)));
    let saved = db.get_template(id).await.unwrap().item;
    assert_eq!(saved.pieces.len(), t.pieces.len());
    assert_eq!(saved.pieces[0].label, "Swivel");
    assert_eq!(
        saved.pieces[0].fill,
        Fill::Fixed(crate::models::Hex::parse("#cc0000").unwrap())
    );
    assert_eq!(saved.pieces.last().unwrap().label, "Keeper");
}

#[tokio::test]
async fn preview_and_moves_show_changes_without_saving() {
    let (app, db) = setup().await;
    let t = two_tone(&db).await;
    let uri = format!("/templates/{HAND_DRAWN}/shapes");

    // Preview: the drawing and problems come from the unsaved rows.
    let mut rows = PieceRow::of(&t);
    rows[0].x = "4999".into();
    let reply = post(&app, &uri, &shapes_form(&rows, "&action=preview")).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.html.contains("Not saved yet."));
    assert!(reply.html.contains("goes past the edge of the canvas"));
    assert!(reply.html.contains("value=\"4999\""), "kept as typed");
    assert_eq!(two_tone(&db).await, t, "nothing saved");

    // An arrow: moved on the page, not saved.
    let rows = PieceRow::of(&t);
    let reply = post(&app, &uri, &shapes_form(&rows, "&move=down:0")).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(
        reply
            .html
            .contains("name=\"piece_label_0\" value=\"Swivel\"")
    );
    assert!(reply.html.contains("name=\"piece_label_1\" value=\"Clip\""));
    assert!(reply.html.contains("Not saved yet."));
    assert_eq!(two_tone(&db).await, t, "nothing saved");

    // A plain page view isn't marked unsaved.
    let page = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    assert!(!page.contains("not saved yet"));
}

#[tokio::test]
async fn shape_mistakes_are_shown_back_and_nothing_saved() {
    let (app, db) = setup().await;
    let t = two_tone(&db).await;
    let mut rows = PieceRow::of(&t);
    rows[0].w = "wide".into();
    rows[2].label = String::new();
    let uri = format!("/templates/{HAND_DRAWN}/shapes");
    let reply = post(&app, &uri, &shapes_form(&rows, "&action=save")).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        reply
            .html
            .contains("Shape 1 (&#34;Clip&#34;): Width must be a whole number")
    );
    assert!(reply.html.contains("Shape 3 needs a label."));
    assert!(reply.html.contains("value=\"wide\""), "kept as typed");
    assert!(!reply.html.contains("not saved yet"), "nothing to preview");
    assert_eq!(two_tone(&db).await, t);
}

// --- Live preview (M4c) ---

#[tokio::test]
async fn the_live_preview_draws_the_form_without_saving() {
    let (app, db) = setup().await;
    let t = two_tone(&db).await;
    let uri = format!("/templates/{HAND_DRAWN}/shapes/preview");

    // Unchanged: drawn, nothing to say about saving.
    let reply = post(&app, &uri, &shapes_form(&PieceRow::of(&t), "")).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.html.contains("id=\"live-drawing\""));
    assert!(reply.html.contains("<svg"));
    assert!(!reply.html.contains("not saved yet"));
    assert!(!reply.html.contains("<html"), "just the panel, not a page");

    // Changed: drawn from the form, marked unsaved, with its problems.
    let mut rows = PieceRow::of(&t);
    rows[0].x = "4999".into();
    let reply = post(&app, &uri, &shapes_form(&rows, "")).await;
    assert!(reply.html.contains("Not saved yet."));
    assert!(reply.html.contains("goes past the edge of the canvas"));
    assert_eq!(two_tone(&db).await, t, "nothing saved");
}

#[tokio::test]
async fn the_live_preview_keeps_the_last_drawing_while_a_row_is_unfinished() {
    let (app, db) = setup().await;
    let t = two_tone(&db).await;
    let mut rows = PieceRow::of(&t);
    rows[0].w = String::new(); // emptied, about to type a new width
    let uri = format!("/templates/{HAND_DRAWN}/shapes/preview");
    let reply = post(&app, &uri, &shapes_form(&rows, "")).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.html.contains("Can't draw this yet:"));
    assert!(reply.html.contains("Width must be a whole number"));
    // No drawing and no problems list: the page keeps the ones it has.
    assert!(!reply.html.contains("live-drawing"));
    assert!(!reply.html.contains("live-problems"));
}

#[tokio::test]
async fn shapes_in_the_drawing_point_to_their_rows() {
    let (app, db) = setup().await;
    let t = two_tone(&db).await;
    let page = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    let all: Vec<String> = (0..t.pieces.len()).map(|i| i.to_string()).collect();
    assert!(page.contains(&format!("data-rows=\"{}\"", all.join(" "))));
    assert!(page.contains(r#"data-piece="0""#));

    // With row 1 removed, the second shape drawn is row 2.
    let mut rows = PieceRow::of(&t);
    rows[1].remove = true;
    let uri = format!("/templates/{HAND_DRAWN}/shapes/preview");
    let reply = post(&app, &uri, &shapes_form(&rows, "")).await;
    assert!(reply.html.contains("data-rows=\"0 2 3 "));
}

#[tokio::test]
async fn the_page_says_which_boxes_each_choice_uses() {
    let (app, _) = setup().await;
    let page = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    assert!(page.contains(r#"<option value="circle" data-uses="x y r""#));
    assert!(page.contains(r#"<option value="fixed" data-uses="hex""#));
    assert!(page.contains(r#"data-field="side""#));
    assert!(page.contains(r#"<script src="/static/editor.js" defer>"#));

    let reply = get(&app, "/static/editor.js").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(
        reply.html.contains("[data-live]"),
        "the script swaps the live parts"
    );
}

#[tokio::test]
async fn the_live_preview_refuses_other_websites() {
    let (app, db) = setup().await;
    let t = two_tone(&db).await;
    let uri = format!("/templates/{HAND_DRAWN}/shapes/preview");
    let reply = post_with(
        &app,
        &uri,
        &shapes_form(&PieceRow::of(&t), ""),
        "cross-site",
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn adding_a_shape_shows_a_ready_row_then_save_keeps_it() {
    // What went wrong in real use: a copied template, shapes added, nothing
    // saved. Now "Add a shape" gives a labelled row (unsaved, said so), and
    // saving the form as it comes back keeps it.
    // (Since M4g-3 only component designs take new shapes.)
    let (app, db) = setup().await;
    let (design, _) = drawn_design(&db).await;
    let id = design.0;
    let page_uri = format!("/components/{id}");
    let copy = db.get_template(design).await.unwrap().item;
    let n = copy.pieces.len();

    let uri = format!("{page_uri}/shapes");
    let reply = post(
        &app,
        &uri,
        &shapes_form(&PieceRow::of(&copy), "&action=add"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    let label = format!("Shape {}", n + 1);
    assert!(
        reply
            .html
            .contains(&format!("name=\"piece_label_{n}\" value=\"{label}\""))
    );
    assert!(reply.html.contains("Not saved yet."));
    assert!(
        reply
            .html
            .contains(r#"form="shapes-form" name="action" value="save""#)
    );
    assert_eq!(db.get_template(TemplateId(id)).await.unwrap().item, copy);

    let mut rows = PieceRow::of(&copy);
    add_row(&copy, &mut rows);
    rows[n].label = "Nameplate".into();
    let reply = post(&app, &uri, &shapes_form(&rows, "&action=save")).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    let saved = db.get_template(TemplateId(id)).await.unwrap().item;
    assert_eq!(saved.pieces.len(), n + 1);
    assert_eq!(saved.pieces[n].label, "Nameplate");
}

#[tokio::test]
async fn duplicating_a_shape_shows_the_copy_unsaved() {
    let (app, db) = setup().await;
    let (id, t) = drawn_design(&db).await;
    let uri = format!("/components/{}/shapes", id.0);
    let reply = post(&app, &uri, &shapes_form(&PieceRow::of(&t), "&duplicate=0")).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(
        reply
            .html
            .contains(r#"name="piece_label_1" value="Clip copy""#)
    );
    assert!(reply.html.contains("Not saved yet."));
    assert_eq!(db.get_template(id).await.unwrap().item, t, "nothing saved");
}

#[tokio::test]
async fn a_fi_collar_starter_at_a_chosen_width() {
    let (app, db) = setup().await;
    let form = |width: &str| {
        format!(
            "name=Fi+{width}&start=fi-classic-collar&strap_width={width}\
             &strap_palette=Biothane&hardware_palette=Hardware+finish&width=240&height=640"
        )
    };
    let narrow = post(&app, "/templates", &form("5/8")).await;
    let wide = post(&app, "/templates", &form("1")).await;
    let get_t = |reply: &Reply| {
        let id: i64 = reply
            .location
            .as_ref()
            .unwrap()
            .rsplit('/')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        TemplateId(id)
    };
    let narrow = db.get_template(get_t(&narrow)).await.unwrap().item;
    let wide = db.get_template(get_t(&wide)).await.unwrap().item;
    let strap_height = |t: &Product| {
        let (_, top, _, bottom) = t.drawn_pieces()[0].shape.bounds();
        bottom - top
    };
    assert_eq!((strap_height(&narrow), strap_height(&wide)), (16, 25));
    assert!(narrow.zone("Fi keeper B").is_some());
    assert!(wide.problems(&demo::palettes()).is_empty());

    // A width that isn't one of the standard ones is refused.
    let reply = post(&app, "/templates", &form("7/8")).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("Choose a strap width."));
}

// --- Built templates (M4e-3) ---

#[tokio::test]
async fn a_built_template_lists_its_components_and_changes_width() {
    let (app, db) = setup().await;
    const FI_CLASSIC: i64 = 5;
    let page = get(&app, &format!("/templates/{FI_CLASSIC}")).await.html;
    assert!(page.contains("Strap and components"));
    assert!(page.contains(r#"<option value="3/4" selected>3/4&#34; (19 mm)</option>"#));
    // Each component is a row of the drawing form.
    assert!(page.contains(r#"<span class="kind-tag">Fi mount</span>"#));
    assert!(page.contains(r#"name="comp_label_5" value="Fi mount" form="shapes-form""#));
    assert!(page.contains(r#"name="comp_rows" value="7""#));
    assert!(page.contains(r#"<option value="Fi keeper B" selected>"#));
    assert!(page.contains("+ Nameplate"));
    // Built shapes say which component drew them, and have no row (-1).
    assert!(page.contains(r#"data-piece="0" data-component="0""#));
    assert!(page.contains(r#"data-rows="-1 -1"#));
    // Components only: no shapes section on a template without old shapes.
    assert!(!page.contains("Old shapes") && !page.contains("+ Add a shape"));

    let before = db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item;
    let uri = format!("/templates/{FI_CLASSIC}/width");
    let reply = post(&app, &uri, "strap_width=1").await;
    assert_eq!(
        reply.location,
        Some(format!("/templates/{FI_CLASSIC}#components"))
    );
    let after = db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item;
    assert_eq!(
        after.build.as_ref().unwrap().width,
        crate::components::StrapWidth::W1
    );
    // The same components in the same places, except the holes: spaced for
    // the wider strap, they slid back to stay on the tail.
    let places = |t: &Product| {
        t.build
            .as_ref()
            .unwrap()
            .components
            .iter()
            .map(|p| (p.label.clone(), p.at))
            .collect::<Vec<_>>()
    };
    let (old, new) = (places(&before), places(&after));
    assert_eq!(old[..6], new[..6]);
    assert!(new[6].1 < old[6].1, "holes {} → {}", old[6].1, new[6].1);
    assert!(after.height > before.height);
    assert!(after.problems(&demo::palettes()).is_empty());

    // Only the page's own choices are accepted; a hand-drawn template has
    // no width to change.
    assert_eq!(
        post(&app, &uri, "strap_width=7/8").await.status,
        StatusCode::BAD_REQUEST
    );
    let hand = format!("/templates/{HAND_DRAWN}/width");
    assert_eq!(
        post(&app, &hand, "strap_width=1").await.status,
        StatusCode::BAD_REQUEST
    );
    // …it offers to start with a strap instead (see below).
    let hand_page = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    assert!(hand_page.contains("Start with a strap"));
    assert!(!hand_page.contains("Change width"));
}

// --- Components (M4f) ---

/// The components section of a template's drawing form, as the page sends
/// it (to append to `shapes_form`).
fn components_form(rows: &[crate::component_rows::ComponentRow]) -> String {
    let mut form = format!("&comp_rows={}", rows.len());
    for (i, r) in rows.iter().enumerate() {
        for (name, value) in [
            ("kind", &r.kind),
            ("label", &r.label),
            ("at", &r.at),
            ("length", &r.length),
            ("end", &r.end),
            ("split", &r.split),
            ("part", &r.part),
            ("part_b", &r.part_b),
            ("hardware", &r.hardware),
            ("hex", &r.hex),
            ("count", &r.count),
        ] {
            form += &format!("&comp_{name}_{i}={}", encode(value));
        }
        form += &format!(
            "&comp_design_{i}={}&comp_slots_{i}={}",
            encode(&r.design),
            r.slots.len()
        );
        for (j, (slot, part)) in r.slots.iter().enumerate() {
            form += &format!(
                "&comp_slot_{i}_{j}={}&comp_slotpart_{i}_{j}={}",
                encode(slot),
                encode(part)
            );
        }
        if r.remove {
            form += &format!("&comp_remove_{i}=on");
        }
    }
    form
}

#[tokio::test]
async fn components_are_added_from_the_tray_moved_and_saved() {
    use crate::component_rows::ComponentRow;
    let (app, db) = setup().await;
    const FI_CLASSIC: i64 = 5;
    let saved = db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item;
    let mut rows = ComponentRow::of(saved.build.as_ref().unwrap());
    let uri = format!("/templates/{FI_CLASSIC}/shapes");

    // The tray: the page comes back with the new row, not saved yet.
    let body = shapes_form(&[], &components_form(&rows)) + "&add_component=keeper";
    let reply = post(&app, &uri, &body).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.html.contains("Not saved yet."));
    assert!(reply.html.contains(r#"name="comp_label_7" value="Keeper""#));
    assert!(reply.html.contains(r#"name="comp_rows" value="8""#));
    assert_eq!(
        db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item,
        saved
    );

    // The live preview draws a moved component without saving it.
    rows[4].at = "150".into(); // the nameplate
    let preview = format!("/templates/{FI_CLASSIC}/shapes/preview");
    let reply = post(&app, &preview, &shapes_form(&[], &components_form(&rows))).await;
    assert!(reply.html.contains("Not saved yet."));
    assert!(reply.html.contains("data-component=\"4\""));

    // A mistake is shown back with the rows as typed.
    rows[6].count = "0".into();
    let body = shapes_form(&[], &components_form(&rows)) + "&action=save";
    let reply = post(&app, &uri, &body).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        reply
            .html
            .contains("Holes must be a whole number from 1 to 30.")
    );
    assert!(reply.html.contains(r#"name="comp_at_4" value="150""#));

    // Save: moved, holes removed.
    rows[6].count = "5".into();
    rows[6].remove = true;
    let body = shapes_form(&[], &components_form(&rows)) + "&action=save";
    let reply = post(&app, &uri, &body).await;
    assert_eq!(
        reply.location,
        Some(format!("/templates/{FI_CLASSIC}#components"))
    );
    let after = db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item;
    let build = after.build.as_ref().unwrap();
    assert_eq!(build.components.len(), 6);
    assert_eq!(
        (build.components[4].label.as_str(), build.components[4].at),
        ("Nameplate", 150)
    );
    assert_eq!(build.width, saved.build.as_ref().unwrap().width);
}

#[tokio::test]
async fn a_shapes_form_without_components_leaves_them_alone() {
    let (app, db) = setup().await;
    const FI_CLASSIC: i64 = 5;
    let saved = db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item;
    let uri = format!("/templates/{FI_CLASSIC}/shapes");
    let reply = post(&app, &uri, &shapes_form(&[], "&action=save")).await;
    assert!(reply.location.is_some());
    let after = db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item;
    assert_eq!(after.build, saved.build);
}

#[tokio::test]
async fn the_drawing_tells_the_script_how_components_move() {
    let (app, _db) = setup().await;
    const FI_CLASSIC: i64 = 5;
    let page = get(&app, &format!("/templates/{FI_CLASSIC}")).await.html;
    assert!(page.contains(r#"data-axis="horizontal""#));
    assert!(page.contains(r#"data-components="0 1 2 3 4 5 6""#));
    assert!(page.contains(r#"data-snap="0:0 0:230 0:440 1:0 2:28"#));
    assert!(page.contains(r#"name="copy_component" value="4""#));
    // A leash hangs down.
    let leash = get(&app, &format!("/templates/{LEASH_TWO_TONE}"))
        .await
        .html;
    assert!(leash.contains(r#"data-axis="vertical""#));
    // A hand-drawn template has none of it.
    let hand = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    assert!(!hand.contains("data-axis"));
}

#[tokio::test]
async fn copying_a_component_into_your_own() {
    use crate::component_rows::ComponentRow;
    let (app, db) = setup().await;
    const FI_CLASSIC: i64 = 5;
    let saved = db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item;
    let mut rows = ComponentRow::of(saved.build.as_ref().unwrap());
    rows[4].at = "150".into(); // an unsaved move: kept on the page
    let uri = format!("/templates/{FI_CLASSIC}/shapes");

    let body = shapes_form(&[], &components_form(&rows)) + "&copy_component=5";
    let reply = post(&app, &uri, &body).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(
        reply
            .html
            .contains("Copied into your components as “Fi mount copy”")
    );
    assert!(
        reply
            .html
            .contains(&format!(r#"href="/components/{NEXT_ID}""#))
    );
    assert!(
        reply.html.contains(r#"value="design:Fi mount copy""#),
        "in the tray"
    );
    assert!(
        reply.html.contains(r#"name="comp_at_4" value="150""#),
        "unsaved kept"
    );
    assert_eq!(
        db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item,
        saved
    );
    let design = db.get_template(TemplateId(NEXT_ID)).await.unwrap().item;
    assert!(design.pieces.iter().any(|p| p.label == "tracker"));

    // Again: a free name. The strap can't be copied.
    let body = shapes_form(&[], &components_form(&rows)) + "&copy_component=5";
    assert!(
        post(&app, &uri, &body)
            .await
            .html
            .contains("“Fi mount copy 2”")
    );
    let body = shapes_form(&[], &components_form(&rows)) + "&copy_component=0";
    let reply = post(&app, &uri, &body).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("The strap can&#39;t be copied"));
}

#[tokio::test]
async fn a_template_without_components_can_start_with_a_strap() {
    let (app, db) = setup().await;
    let page = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    assert!(page.contains("Start with a strap"));
    assert!(!page.contains("data-axis"));
    let uri = format!("/templates/{HAND_DRAWN}/strap");

    // A bad length is shown back with the form as typed.
    let reply = post(&app, &uri, "strap_width=1&axis=vertical&length=0&part=").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        reply
            .html
            .contains("The strap length must be a whole number")
    );
    assert!(reply.html.contains(r#"<option value="vertical" selected>"#));

    // Started: a strap with a new "Strap" part, then the tray is there.
    let reply = post(&app, &uri, "strap_width=1&axis=vertical&length=300&part=").await;
    assert_eq!(
        reply.location,
        Some(format!("/templates/{HAND_DRAWN}#components"))
    );
    let t = db.get_template(TemplateId(HAND_DRAWN)).await.unwrap().item;
    let build = t.build.as_ref().unwrap();
    assert_eq!(build.components.len(), 1);
    assert!(t.zone("Strap").is_some());
    assert!(!t.pieces.is_empty(), "the hand-drawn shapes stay");
    let page = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    assert!(page.contains("+ Keeper"));
    assert!(page.contains(r#"data-axis="vertical""#));
    assert!(!page.contains("Start with a strap"));

    // Only once; and only the page's own choices.
    assert_eq!(
        post(&app, &uri, "strap_width=1&axis=vertical&length=300&part=")
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
    let blank_uri = format!("/templates/{LEASH_TWO_TONE}/strap");
    assert_eq!(
        post(&app, &blank_uri, "strap_width=7/8&axis=up&length=300&part=")
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn the_tray_works_on_a_template_without_a_strap() {
    let (app, db) = setup().await;
    let page = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    assert!(page.contains(r#"name="add_component" value="nameplate""#));
    let uri = format!("/templates/{HAND_DRAWN}/strap");
    let reply = post(
        &app,
        &uri,
        "strap_width=5/8&axis=horizontal&length=300&part=&add_component=nameplate",
    )
    .await;
    assert_eq!(
        reply.location,
        Some(format!("/templates/{HAND_DRAWN}#comp-1"))
    );
    let t = db.get_template(TemplateId(HAND_DRAWN)).await.unwrap().item;
    let labels: Vec<_> = t
        .build
        .as_ref()
        .unwrap()
        .components
        .iter()
        .map(|p| p.label.as_str())
        .collect();
    assert_eq!(labels, ["Strap", "Nameplate"]);
    assert_eq!(
        post(
            &app,
            &uri,
            "strap_width=5/8&axis=horizontal&length=300&part=&add_component=teapot"
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
}

// --- Component designs (M4g-1) ---

#[tokio::test]
async fn designing_a_component() {
    let (app, db) = setup().await;
    let page = get(&app, "/components").await.html;
    assert!(page.contains("No components of your own yet."));

    // Mistakes are shown back; a name is needed.
    let reply = post(&app, "/components", "name=&strap_width=5%2F8").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.html.contains("Give the component a name."));

    let reply = post(&app, "/components", "name=Triangle+keeper&strap_width=1").await;
    assert_eq!(reply.location, Some(format!("/components/{NEXT_ID}")));
    let id = TemplateId(NEXT_ID);
    assert_eq!(
        db.design_width(id).await.unwrap(),
        Some(crate::components::StrapWidth::W1)
    );

    // Its editor: the template editor in design mode.
    let page = get(&app, &format!("/components/{NEXT_ID}")).await.html;
    assert!(page.contains("Color slots"));
    assert!(page.contains(r#"<g class="reference""#));
    assert!(page.contains(&format!(r#"action="/components/{NEXT_ID}/parts""#)));
    assert!(page.contains("this component can be placed on templates"));
    assert!(!page.contains("Start with a strap"));
    assert!(!page.contains("Duplicate</a>"));

    // Its forms come back to it.
    let uri = format!("/components/{NEXT_ID}/settings");
    let reply = post(&app, &uri, "name=Tri+keeper&width=200&height=100").await;
    assert_eq!(reply.location, Some(format!("/components/{NEXT_ID}")));
    let uri = format!("/components/{NEXT_ID}/width");
    let reply = post(&app, &uri, "strap_width=3%2F8").await;
    assert_eq!(
        reply.location,
        Some(format!("/components/{NEXT_ID}#design"))
    );
    let uri = format!("/templates/{NEXT_ID}/strap");
    assert_eq!(
        post(&app, &uri, "strap_width=1&axis=horizontal&length=300&part=")
            .await
            .status,
        StatusCode::BAD_REQUEST,
        "a design never gets a strap"
    );

    // Listed with the components, not the templates.
    let components = get(&app, "/components").await.html;
    assert!(components.contains("Tri keeper") && components.contains("at 3/8"));
    assert!(!get(&app, "/templates").await.html.contains("Tri keeper"));
    assert!(
        db.list_templates()
            .await
            .unwrap()
            .iter()
            .all(|t| t.id != id)
    );

    // A repeated name is explained.
    let reply = post(&app, "/components", "name=tri+KEEPER&strap_width=1").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        reply
            .html
            .contains("There&#39;s already a template or component called")
    );

    let reply = post(&app, &format!("/components/{NEXT_ID}/delete"), "").await;
    assert_eq!(reply.location, Some("/components".into()));
    assert_eq!(db.design_width(id).await.unwrap(), None);
}

// --- Your own components on templates (M4g-2) ---

#[tokio::test]
async fn placing_your_own_component_on_a_template() {
    use crate::component_rows::ComponentRow;
    let (app, db) = setup().await;
    const FI_CLASSIC: i64 = 5;
    post(&app, "/components", "name=Tri+keeper&strap_width=5%2F8").await;
    let design = format!("/components/{NEXT_ID}");

    // The tray offers it, on built templates and on ones without a strap.
    let page = get(&app, &format!("/templates/{FI_CLASSIC}")).await.html;
    assert!(page.contains(r#"value="design:Tri keeper""#));
    assert!(page.contains(">+ Tri keeper</button>"));
    let hand = get(&app, &format!("/templates/{HAND_DRAWN}")).await.html;
    assert!(hand.contains(r#"value="design:Tri keeper""#));

    // Added: a row with a part select per slot, not saved yet.
    let saved = db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item;
    let rows = ComponentRow::of(saved.build.as_ref().unwrap());
    let uri = format!("/templates/{FI_CLASSIC}/shapes");
    let body = shapes_form(&[], &components_form(&rows)) + "&add_component=design%3ATri+keeper";
    let reply = post(&app, &uri, &body).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.html.contains("Your component: Tri keeper"));
    assert!(reply.html.contains(r#"name="comp_slotpart_7_0""#));
    assert!(reply.html.contains(r#"data-component="7""#), "drawn");

    // Saved with its slot filled.
    let designs = db.list_custom_designs().await.unwrap();
    let mut rows = rows;
    let n = rows.len();
    crate::component_rows::add_component(&saved, &mut rows, "design:Tri keeper", &designs);
    rows[n].slots[0].1 = "Nameplate".into();
    let body = shapes_form(&[], &components_form(&rows)) + "&action=save";
    let reply = post(&app, &uri, &body).await;
    assert!(reply.location.is_some(), "{}", reply.html);
    let after = db.get_template(TemplateId(FI_CLASSIC)).await.unwrap().item;
    assert!(after.problems(&demo::palettes()).is_empty());
    assert!(
        after
            .drawn_pieces()
            .iter()
            .any(|p| p.label == "Tri keeper · Shape 1" && p.fill == Fill::Zone("Nameplate".into()))
    );

    // The design can't be deleted while the collar uses it.
    let reply = post(&app, &format!("{design}/delete"), "").await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert!(
        reply
            .html
            .contains("can&#39;t be deleted while these templates use it: Fi collar")
    );
}

// --- The customer view (M5a) ---

#[tokio::test]
async fn customers_see_only_ready_templates() {
    let (app, db) = setup().await;
    // A draft (a blank template has no parts) and a component design.
    post(
        &app,
        "/templates",
        "name=Draft+one&start=blank&width=100&height=100&strap_palette=Biothane&hardware_palette=Hardware+finish&strap_width=5%2F8",
    )
    .await;
    post(&app, "/components", "name=My+charm&strap_width=5%2F8").await;
    let list = get(&app, "/try").await.html;
    assert!(list.contains("Leash: two tone"));
    assert!(!list.contains("Draft one") && !list.contains("My charm"));
    assert!(!list.contains(r#"href="/components""#), "no maker menu");

    // Drafts and designs aren't found by address either.
    let ids: Vec<i64> = db
        .list_templates()
        .await
        .unwrap()
        .iter()
        .filter(|t| t.item.name == "Draft one")
        .map(|t| t.id.0)
        .collect();
    assert_eq!(
        get(&app, &format!("/try/{}", ids[0])).await.status,
        StatusCode::NOT_FOUND
    );
    let design = db.list_designs().await.unwrap()[0].0.id.0;
    assert_eq!(
        get(&app, &format!("/try/{design}")).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn tap_a_color_then_a_part_on_the_customer_page() {
    let (app, _db) = setup().await;
    let page = get(&app, &format!("/try/{LEASH_TWO_TONE}")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.html.contains("Tap a color</strong>, then tap a part"));
    assert!(page.html.contains("Colors on screen are approximate"));
    // Colors are links that put them in hand; parts in the drawing are links.
    assert!(page.html.contains(&format!(
        r#"href="/try/{LEASH_TWO_TONE}?palette=Biothane&#38;pick=Juniper""#
    )));
    assert!(page.html.contains(r#"class="tap" aria-label="Strap: "#));
    // Out of stock: shown, not a link.
    assert!(
        page.html
            .contains(r#"<span class="swatch-button unavailable">"#)
    );

    // With Juniper in hand, the hint changes.
    let picked = format!("/try/{LEASH_TWO_TONE}?palette=Biothane&pick=Juniper");
    let page = get(&app, &picked).await.html;
    assert!(page.contains("Now tap a part</strong> to make it Juniper."));
    assert!(page.contains(r#"class="swatch-button picked" aria-current="true""#));

    // Tap the strap: painted, back to a clean address that keeps it all.
    let reply = get(&app, &format!("{picked}&tap=Strap")).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    let painted =
        format!("/try/{LEASH_TWO_TONE}?part%3AStrap=Juniper&palette=Biothane&pick=Juniper");
    assert_eq!(reply.location, Some(painted.clone()));
    let page = get(&app, &painted).await.html;
    assert!(page.contains(r#"aria-label="Strap: Juniper""#));

    // Hardware doesn't come in Juniper: said so, nothing changes.
    let page = get(&app, &format!("{painted}&tap=Hardware")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.html
            .contains("Hardware doesn&#39;t come in Juniper. It comes in: Silver")
    );
}

#[tokio::test]
async fn the_customer_page_marks_what_its_script_swaps() {
    let (app, _db) = setup().await;
    let page = get(&app, &format!("/try/{LEASH_TWO_TONE}")).await.html;
    assert!(page.contains(r#"<script src="/static/try.js" defer></script>"#));
    for id in ["try-svg", "try-parts", "try-colors"] {
        assert!(page.contains(&format!(r#"id="{id}""#)), "{id}");
    }
    assert!(page.contains(r#"id="try-hint" aria-live="polite""#));
    assert!(page.contains(r#"<div id="try-message" role="alert"></div>"#));
    assert!(page.contains(r#"data-focus="color:Biothane:Juniper""#));
    assert!(page.contains(r#"data-focus="part:Strap""#));
    let script = get(&app, "/static/try.js").await;
    assert_eq!(script.status, StatusCode::OK);
    assert!(script.html.contains("history.pushState"));
}

// --- Trying colors in the editor (M5c) ---

#[tokio::test]
async fn trying_colors_on_the_editors_drawing() {
    use crate::component_rows::ComponentRow;
    let (app, db) = setup().await;
    let page = get(&app, &format!("/templates/{LEASH_TWO_TONE}"))
        .await
        .html;
    assert!(page.contains(r#"<div id="live-try" data-live class="try-colors-editor">"#));
    assert!(page.contains(r#"data-try-palette="Biothane" data-try-color="Moss""#));
    assert!(page.contains("Only for trying: not saved."));

    let saved = db
        .get_template(TemplateId(LEASH_TWO_TONE))
        .await
        .unwrap()
        .item;
    let form = shapes_form(
        &[],
        &components_form(&ComponentRow::of(saved.build.as_ref().unwrap())),
    );
    let uri = format!("/templates/{LEASH_TWO_TONE}/shapes/preview");

    // Pick Moss: in hand, said so.
    let reply = post(
        &app,
        &uri,
        &format!("{form}&try_pick_palette=Biothane&try_pick=Moss"),
    )
    .await
    .html;
    assert!(reply.contains(r#"id="live-try" data-live data-picked"#));
    assert!(reply.contains(r#"name="try:palette" value="Biothane""#));
    assert!(reply.contains("make it Moss; Esc to stop."));

    // Tap the strap: painted in the drawing, kept in the fields.
    let held = format!("{form}&try%3Apalette=Biothane&try%3Apick=Moss");
    let reply = post(&app, &uri, &format!("{held}&try_tap=Strap"))
        .await
        .html;
    assert!(reply.contains(r#"name="try:part:Strap" value="Moss""#));
    assert!(reply.contains("Strap: Moss</title>"));

    // The hardware doesn't come in Moss: said why, as on the customer page.
    let reply = post(&app, &uri, &format!("{held}&try_tap=Hardware"))
        .await
        .html;
    assert!(reply.contains("Hardware doesn&#39;t come in Moss."));

    // Esc puts the color down; nothing is ever saved.
    let reply = post(
        &app,
        &uri,
        &format!("{held}&try%3Apart%3AStrap=Moss&try_drop=on"),
    )
    .await
    .html;
    assert!(!reply.contains("data-picked") && reply.contains("Strap: Moss</title>"));
    assert_eq!(
        db.get_template(TemplateId(LEASH_TWO_TONE))
            .await
            .unwrap()
            .item,
        saved
    );
}

#[tokio::test]
async fn a_fi_mounts_two_keepers_get_parts_of_their_own() {
    use crate::component_rows::ComponentRow;
    let (app, db) = setup().await;
    let collar = db
        .list_templates()
        .await
        .unwrap()
        .into_iter()
        .find(|t| {
            t.item.build.is_some()
                && t.item.zone("Tip").is_some()
                && t.item.zone("Keeper").is_some()
        })
        .expect("the two-tone collar example");
    let (id, saved) = (collar.id.0, collar.item);
    assert!(saved.zone("Fi keeper A").is_none());
    let mut rows = ComponentRow::of(saved.build.as_ref().unwrap());
    let uri = format!("/templates/{id}/shapes");

    // From the tray: each keeper offers (and has) a new part of its own.
    let body = shapes_form(&[], &components_form(&rows)) + "&add_component=fi_mount";
    let page = post(&app, &uri, &body).await.html;
    assert!(
        page.contains(
            r#"<option value="new:Fi keeper A" selected>New part “Fi keeper A”</option>"#
        )
    );
    assert!(
        page.contains(
            r#"<option value="new:Fi keeper B" selected>New part “Fi keeper B”</option>"#
        )
    );

    // Saved: two new parts, so customers can color each side.
    let n = crate::component_rows::add_component(&saved, &mut rows, "fi_mount", &[]).unwrap();
    rows[n].at = "180".into();
    let body = shapes_form(&[], &components_form(&rows)) + "&action=save";
    assert!(post(&app, &uri, &body).await.location.is_some());
    let after = db.get_template(TemplateId(id)).await.unwrap().item;
    assert_eq!(after.zone("Fi keeper A").unwrap().palette, "Biothane");
    assert!(after.zone("Fi keeper B").is_some());
    let customer = get(&app, &format!("/try/{id}")).await.html;
    assert!(customer.contains(r#"data-focus="part:Fi keeper A""#));
    assert!(customer.contains(r#"data-focus="part:Fi keeper B""#));
}
