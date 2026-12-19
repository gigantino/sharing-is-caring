use super::{
    Client, Details, Preview, Research, Result, array, count, date, doi_path, html, json, text,
};
use serde_json::Value;

pub(super) async fn fetch(client: &Client, kind: Research, id: &str) -> Result<Preview> {
    let server = if kind == Research::BioRxiv {
        "biorxiv"
    } else {
        "medrxiv"
    };
    let (doi, version) = id
        .rsplit_once('v')
        .filter(|(_, suffix)| suffix.bytes().all(|c| c.is_ascii_digit()))
        .map_or((id, None), |(doi, n)| (doi, n.parse::<u64>().ok()));
    let path = doi_path(doi).ok_or("invalid preprint DOI")?;
    let data = json(
        client,
        &format!("https://api.biorxiv.org/details/{server}/{path}"),
        2600,
    )
    .await?;
    let item = array(&data["collection"])
        .filter(|v| {
            text(&v["doi"]).eq_ignore_ascii_case(doi)
                && text(&v["server"]).eq_ignore_ascii_case(server)
                && version.is_none_or(|n| count(&v["version"]) == Some(n))
        })
        .max_by_key(|v| count(&v["version"]))
        .ok_or("missing preprint version")?;
    preprint(item, doi, version)
}

fn preprint(item: &Value, doi: &str, version: Option<u64>) -> Result<Preview> {
    let mut details = Details {
        authors: text(&item["authors"])
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
        date: date(text(&item["date"])),
        kind: "Preprint".into(),
        topics: vec![text(&item["category"]).into()],
        doi: Some(doi.into()),
        ..Details::default()
    };
    if version.is_none()
        && let Some(n) = count(&item["version"])
    {
        details.facts.push(format!("v{n}"));
    }
    if let Some(path) = doi_path(text(&item["published"])) {
        details.links.push((
            "Published version".into(),
            format!("https://doi.org/{path}"),
        ));
    }
    let license = text(&item["license"]);
    if license.starts_with("cc_") && license != "cc_no" {
        details.facts.push(license.replace('_', " ").to_uppercase());
    }
    details.preview(
        text(&item["title"]),
        &html::plain_text(text(&item["abstract"])),
    )
}
