use super::{Client, Details, Preview, Result, array, json, strings, text};
use serde_json::Value;

pub(super) async fn fetch(client: &Client, id: &str) -> Result<Preview> {
    for api in ["api2", "api"] {
        let endpoint = format!("https://{api}.openreview.net/notes?id={id}");
        let Ok(data) = json(client, &endpoint, 1700).await else {
            continue;
        };
        if let Some(note) = array(&data["notes"]).find(|n| n["id"] == id) {
            return paper(note, id);
        }
    }
    Err("missing OpenReview paper")
}

fn paper(note: &Value, id: &str) -> Result<Preview> {
    if !note["readers"].is_null() && !array(&note["readers"]).any(|r| r == "everyone") {
        return Err("unavailable paper");
    }
    let field = |key: &str| {
        let raw = &note["content"][key];
        raw.get("value").unwrap_or(raw)
    };
    let mut details = Details {
        authors: strings(field("authors")),
        venue: text(field("venue")).into(),
        topics: strings(field("keywords")),
        date: ["pdate", "cdate"]
            .iter()
            .find_map(|k| note[*k].as_i64())
            .and_then(|ts| crate::render::date(ts / 1000))
            .unwrap_or_default(),
        ..Details::default()
    };
    if !text(field("pdf")).is_empty() {
        details
            .links
            .push(("PDF".into(), format!("https://openreview.net/pdf?id={id}")));
    }
    let summary = text(field("TL;DR"));
    if !summary.is_empty() {
        details.facts.push(summary.into());
    }
    details.preview(text(field("title")), text(field("abstract")))
}
