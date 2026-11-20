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
use crate::models::{Availability, PaletteId, SwatchId};

async fn setup() -> (Router, Repository) {
    let db = Repository::in_memory().await.unwrap();
    demo::seed(&db).await.unwrap();
    (router(AppState { db: db.clone() }), db)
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
async fn home_draws_every_template_with_example_colors() {
    let (app, _) = setup().await;
    let reply = get(&app, "/").await;
    assert_eq!(reply.status, StatusCode::OK);
    for name in ["Leash: single color", "Leash: two tone", "Collar: two tone"] {
        assert!(reply.html.contains(name), "{name}");
    }
    // Real SVG, not escaped text, with tappable zones.
    assert_eq!(reply.html.matches("<svg ").count(), 3);
    assert!(reply.html.contains(r#"data-zone="Hardware""#));
    // Parts sharing a palette take its colors in turn: Cherry, Tangerine...
    assert!(reply.html.contains(r##"fill="#c8323c""##), "Cherry strap");
    assert!(reply.html.contains(r##"fill="#f07a2a""##), "Tangerine tip");
    assert!(reply.html.contains("Silver"));
    assert!(!reply.html.contains("Needs fixing"));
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
        reply
            .html
            .contains("Used by Collar: two tone, Leash: single color, Leash: two tone")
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
    let home = get(&app, "/").await;
    assert!(!home.html.contains("Needs fixing"));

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
