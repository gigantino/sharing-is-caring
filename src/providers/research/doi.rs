use super::{
    Client, Details, Preview, Result, array, date, doi_path, html, json, pubmed, strings, text,
};
use serde_json::Value;

pub(super) async fn fetch(client: &Client, id: &str) -> Result<Preview> {
    let path = doi_path(id).ok_or("invalid DOI")?;
    let result = json(
        client,
        &format!("https://api.crossref.org/works/{path}"),
        1600,
    )
    .await
    .and_then(|data| crossref(&data["message"], id));
    match result {
        Ok(mut paper) => {
            if paper.text.is_empty() {
                let extra = pubmed::by_doi(client, id).await;
                paper.fallback = extra.is_err();
                let Ok(Some(source)) = extra else {
                    return Ok(paper);
                };
                paper.text = source.text;
                if let (Some(details), Some(other)) = (&mut paper.research, source.research) {
                    if other.is_notice() {
                        details.kind = other.kind;
                    }
                    details.links.extend(other.links);
                    if details.topics.is_empty() {
                        details.topics = other.topics;
                    }
                }
            }
            Ok(paper)
        }
        Err(_) => {
            let data = json(
                client,
                &format!("https://api.datacite.org/dois/{path}"),
                1400,
            )
            .await;
            if let Ok(data) = data
                && let Ok(paper) = datacite(&data["data"]["attributes"], id)
            {
                return Ok(paper);
            }
            pubmed::by_doi(client, id).await?.ok_or("missing DOI")
        }
    }
}

fn authors(list: &Value, given: &str, family: &str) -> Vec<String> {
    array(list)
        .filter_map(|a| {
            let name = format!("{} {}", text(&a[given]), text(&a[family]));
            let label = if name.trim().is_empty() {
                text(&a["name"])
            } else {
                name.trim()
            };
            (!label.is_empty()).then(|| label.to_owned())
        })
        .collect()
}

fn crossref(data: &Value, id: &str) -> Result<Preview> {
    if !text(&data["DOI"]).eq_ignore_ascii_case(id) {
        return Err("unrelated DOI");
    }
    let kind = match text(&data["type"]) {
        "journal-article" => "Journal article",
        "proceedings-article" => "Conference paper",
        "posted-content" => "Preprint",
        "book-chapter" => "Book chapter",
        "dataset" => "Dataset",
        "book" => "Book",
        _ => "",
    };
    let issued = &data["issued"]["date-parts"][0];
    let parts = array(issued)
        .filter_map(Value::as_u64)
        .map(|n| format!("{n:02}"))
        .collect::<Vec<_>>()
        .join("-");
    let mut details = Details {
        authors: authors(&data["author"], "given", "family"),
        venue: strings(&data["container-title"])
            .into_iter()
            .next()
            .unwrap_or_else(|| text(&data["publisher"]).into()),
        date: date(&parts),
        kind: kind.into(),
        topics: strings(&data["subject"]),
        doi: Some(id.into()),
        ..Details::default()
    };
    let volume = text(&data["volume"]);
    let issue = text(&data["issue"]);
    if !volume.is_empty() {
        details.facts.push(if issue.is_empty() {
            format!("Vol. {volume}")
        } else {
            format!("Vol. {volume} ({issue})")
        });
    }
    let pages = text(&data["page"]);
    if !pages.is_empty() {
        details.facts.push(format!("pp. {pages}"));
    } else if !text(&data["article-number"]).is_empty() {
        details
            .facts
            .push(format!("Article {}", text(&data["article-number"])));
    }
    details.number(&data["is-referenced-by-count"], "citation");
    details.number(&data["reference-count"], "reference");
    let title = html::plain_text(text(&data["title"][0]));
    let abstract_html = text(&data["abstract"])
        .replace("<jats:title>", "<h4>")
        .replace("</jats:title>", "</h4>")
        .replace("<jats:", "<")
        .replace("</jats:", "</");
    details.preview(&title, &super::abstract_text(&abstract_html))
}

fn datacite(data: &Value, id: &str) -> Result<Preview> {
    if !text(&data["doi"]).eq_ignore_ascii_case(id) {
        return Err("unrelated record");
    }
    let mut details = Details {
        authors: authors(&data["creators"], "givenName", "familyName"),
        venue: text(&data["publisher"]).into(),
        date: data["publicationYear"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or_default(),
        kind: text(&data["types"]["resourceTypeGeneral"]).into(),
        topics: array(&data["subjects"])
            .map(|v| text(&v["subject"]).into())
            .collect(),
        doi: Some(id.into()),
        ..Details::default()
    };
    let version = text(&data["version"]);
    if !version.is_empty() {
        details.facts.push(format!("Version {version}"));
    }
    let license = text(&data["rightsList"][0]["rights"]);
    if !license.is_empty() {
        details.facts.push(license.into());
    }
    details.number(&data["citationCount"], "citation");
    details.number(&data["downloadCount"], "download");
    let abstract_text = array(&data["descriptions"])
        .find(|v| v["descriptionType"] == "Abstract" && !text(&v["description"]).is_empty())
        .unwrap_or(&data["descriptions"][0]);
    details.preview(
        text(&data["titles"][0]["title"]),
        &html::plain_text(text(&abstract_text["description"])),
    )
}
