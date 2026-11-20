//! M1 demo: draws each example template with an example color choice and
//! writes the SVGs to `demo/`, so you can open them in a browser.
//! (The web app replaces this in M2/M4.)

use dog_accessory_visualizer::{demo, models::Design, render};
use std::{error::Error, fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let palette = demo::palette();
    let out_dir = Path::new("demo");
    fs::create_dir_all(out_dir)?;

    // A customer's choices, applied by zone name; templates without a zone
    // (the single color leash has no Tip) simply skip it.
    let choices = [("Strap", "Juniper"), ("Tip", "Lilac"), ("Keeper", "Marigold")];

    for template in demo::templates() {
        let problems = template.problems();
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
                design.paint(&template, &palette, zone, swatch)?;
            }
        }

        let file = out_dir.join(format!("{}.svg", slug(&template.name)));
        fs::write(&file, render::svg(&template, &design, &palette))?;

        let summary: Vec<String> = design
            .summary(&template, &palette)
            .into_iter()
            .map(|(zone, s)| format!("{zone}: {}", s.map_or("(none)", |s| s.name.as_str())))
            .collect();
        println!("{:<22} {}  →  {}", template.name, summary.join(", "), file.display());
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
