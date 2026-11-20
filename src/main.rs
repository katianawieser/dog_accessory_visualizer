//! Starts the web app: opens (or creates) the database, adds the examples to
//! a brand-new one, and serves the pages until Ctrl+C.

use dog_accessory_visualizer::db::Repository;
use dog_accessory_visualizer::demo;
use dog_accessory_visualizer::photos::PhotoStore;
use dog_accessory_visualizer::photos::convert::PhotoConverter;
use dog_accessory_visualizer::web::{AppState, router};
use std::error::Error;

/// The database file, unless `DATABASE_URL` says otherwise.
const DEFAULT_DATABASE_URL: &str = "sqlite:visualizer.db";
/// Port 3001, so it can run next to Munchiko Calendar (on 3000).
/// 127.0.0.1 means only this computer can reach it.
const DEFAULT_ADDRESS: &str = "127.0.0.1:3001";
/// Where uploaded photos go, unless `PHOTOS_DIR` says otherwise.
const DEFAULT_PHOTOS_DIR: &str = "photos";

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| DEFAULT_DATABASE_URL.into());
    let db = Repository::connect(&url).await?;
    // Only a brand-new database gets the examples; once you've cleared them
    // out, they don't come back.
    if !db.has_data().await? {
        demo::seed(&db).await?;
        println!("New database: added the example palettes and templates");
    }

    let address = std::env::var("ADDRESS").unwrap_or_else(|_| DEFAULT_ADDRESS.into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("The visualizer is running at http://{address} (Ctrl+C to stop)");

    let photos_dir = std::env::var("PHOTOS_DIR").unwrap_or_else(|_| DEFAULT_PHOTOS_DIR.into());
    let mut state = AppState::new(db, PhotoStore::new(&photos_dir));
    state.converter = PhotoConverter::system();
    println!(
        "Photos are kept in {photos_dir}/; HEIC and AVIF photos are {}",
        state.converter.describe()
    );

    axum::serve(listener, router(state))
        // Finish requests in progress before stopping on Ctrl+C.
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
