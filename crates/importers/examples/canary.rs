//! Live canary: imports a few real public model pages and checks the parsed result still has the
//! essential fields, so a change in Printables, MakerWorld or Thingiverse shows up before a user
//! hits it. It talks to the real sites, so nothing runs it on pull requests: it is the `canary`
//! workflow (manual, and report-only inside a release candidate).
//!
//!   cargo run -p lima-importers --example canary
//!
//! The models are listed in `crates/importers/canary-urls.txt`. Thingiverse needs an app token in
//! `LIMA_THINGIVERSE_TOKEN`; without one its models are skipped (and said so). Prints a Markdown
//! table, and exits 1 if any model that was tried failed.

use std::time::Duration;

use lima_importers::{RemoteModel, Source, Tokens, client, fetch_model, parse_url};

const URLS: &str = include_str!("../canary-urls.txt");

/// What a successful import must have. Returns what is missing.
fn missing_fields(model: &RemoteModel, expected_id: &str) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if model.name.trim().is_empty() {
        missing.push("name");
    }
    if model.source_id != expected_id {
        missing.push("id");
    }
    if model.author.as_deref().is_none_or(|a| a.trim().is_empty()) {
        missing.push("author");
    }
    if model.images.is_empty() {
        missing.push("images");
    }
    if model.files.is_empty() {
        missing.push("files");
    }
    missing
}

fn site(source: Source) -> &'static str {
    match source {
        Source::Printables => "Printables",
        Source::Makerworld => "MakerWorld",
        Source::Thingiverse => "Thingiverse",
    }
}

#[tokio::main]
async fn main() {
    let thingiverse = std::env::var("LIMA_THINGIVERSE_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty());
    let tokens = Tokens {
        thingiverse: thingiverse.as_deref(),
        ..Tokens::default()
    };
    let client = client();

    println!("### Importer canary\n");
    println!("| Site | Model | Result | Detail |");
    println!("|------|-------|--------|--------|");

    let mut failed = 0;
    let mut tried = 0;
    for line in URLS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let Some(model) = parse_url(line) else {
            failed += 1;
            println!("| ? | {line} | ❌ fail | not a recognised model URL |");
            continue;
        };
        let name = site(model.source);
        if model.source == Source::Thingiverse && thingiverse.is_none() {
            println!(
                "| {name} | {line} | ⏭️ skipped | no LIMA_THINGIVERSE_TOKEN (repository secret THINGIVERSE_TOKEN) |"
            );
            eprintln!("::notice::canary: {name} skipped, no app token configured");
            continue;
        }
        tried += 1;
        let result = tokio::time::timeout(
            Duration::from_secs(60),
            fetch_model(&client, &model, tokens),
        )
        .await;
        let (ok, detail) = match result {
            Err(_) => (false, "timed out after 60s".to_string()),
            Ok(Err(e)) => (false, e.to_string()),
            Ok(Ok(parsed)) => {
                let missing = missing_fields(&parsed, &model.id);
                if missing.is_empty() {
                    (
                        true,
                        format!(
                            "“{}”, {} image(s), {} file(s)",
                            parsed.name.trim(),
                            parsed.images.len(),
                            parsed.files.len()
                        ),
                    )
                } else {
                    (false, format!("missing {}", missing.join(", ")))
                }
            }
        };
        if !ok {
            failed += 1;
            eprintln!("::warning::canary: {name} {line}: {detail}");
        }
        println!(
            "| {name} | {line} | {} | {} |",
            if ok { "✅ pass" } else { "❌ fail" },
            detail.replace('|', "\\|").replace('\n', " ")
        );
    }

    println!("\n{tried} tried, {failed} failed.");
    if failed > 0 {
        std::process::exit(1);
    }
}
