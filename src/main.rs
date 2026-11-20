//! M2 demo: opens (or creates) the database, adds the examples to a new one,
//! then draws every saved template with an example color choice into
//! `demo/*.svg`, so you can open them in a browser. (The web app replaces
//! this in M4/M5.)

use dog_accessory_visualizer::{db::Repository, demo, models::Design, render};
use std::{error::Error, fs, path::Path};

/// The database file, unless `DATABASE_URL` says otherwise.
const DEFAULT_DATABASE_URL: &str = "sqlite:visualizer.db";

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

    let palettes: Vec<_> = db
        .list_palettes()
        .await?
        .into_iter()
        .map(|p| p.item)
        .collect();
    let out_dir = Path::new("demo");
    fs::create_dir_all(out_dir)?;

    // A customer's choices, applied by zone name; templates without a zone
    // (the single color leash has no Tip) simply skip it.
    let choices = [
        ("Strap", "Juniper"),
        ("Tip", "Lilac"),
        ("Keeper", "Marigold"),
        ("Hardware", "Brass"),
    ];

    for saved in db.list_templates().await? {
        let template = saved.item;
        let problems = template.problems(&palettes);
        if !problems.is_empty() {
            eprintln!("{} has problems:", template.name);
            for p in problems {
                eprintln!("  - {p}");
            }
            continue;
        }

        let mut design = Design::new();
        for (zone, swatch) in choices {
            if template.zone(zone).is_some() {
                design.paint(&template, &palettes, zone, swatch)?;
            }
        }

        let file = out_dir.join(format!("{}.svg", slug(&template.name)));
        fs::write(&file, render::svg(&template, &design, &palettes))?;

        let summary: Vec<String> = design
            .summary(&template, &palettes)
            .into_iter()
            .map(|(zone, s)| format!("{zone}: {}", s.map_or("(none)", |s| s.name.as_str())))
            .collect();
        println!(
            "{:<22} {}  →  {}",
            template.name,
            summary.join(", "),
            file.display()
        );
    }
    Ok(())
}

/// "Leash: two tone" → "leash-two-tone"
fn slug(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
