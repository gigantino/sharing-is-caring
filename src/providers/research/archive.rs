use super::{Client, Details, Media, Preview, Result, array, count, json, strings, text};
use serde_json::Value;

pub(super) async fn fetch(client: &Client, id: &str) -> Result<Preview> {
    let data = json(client, &format!("https://archive.org/metadata/{id}"), 6000).await?;
    let item = &data["metadata"];
    if text(&item["identifier"]) != id || flag(&data["is_dark"]) || flag(&item["private"]) {
        return Err("unavailable archive record");
    }
    let kind = match text(&item["mediatype"]) {
        "texts" => "Text",
        "movies" => "Video",
        "audio" => "Audio",
        "software" => "Software",
        "image" => "Image",
        "collection" => "Collection",
        _ => "",
    };
    let mut details = Details {
        authors: strings(&item["creator"]),
        venue: strings(&item["publisher"]).join(", "),
        kind: kind.into(),
        date: ["date", "year"]
            .iter()
            .map(|k| text(&item[*k]))
            .find(|s| !s.is_empty())
            .unwrap_or_default()
            .into(),
        topics: strings(&item["subject"]),
        ..Details::default()
    };
    if count(&item["imagecount"]).is_some_and(|n| n > 0) {
        details.number(&item["imagecount"], "scan");
    }
    let runtime = text(&item["runtime"]);
    if !runtime.is_empty() {
        details.facts.push(runtime.into())
    }
    if !flag(&item["access-restricted-item"]) && !flag(&data["is_restricted"]) {
        for (format, label) in [
            ("Text PDF", "PDF"),
            ("EPUB", "EPUB"),
            ("DjVuTXT", "Plain text"),
        ] {
            if let Some(file) =
                array(&data["files"]).find(|f| f["format"] == format && !flag(&f["private"]))
            {
                let name = text(&file["name"]);
                if !name.is_empty()
                    && !matches!(name, "." | "..")
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                {
                    details.links.push((
                        label.into(),
                        format!("https://archive.org/download/{id}/{name}"),
                    ));
                }
            }
        }
    }
    let mut preview = details.preview(
        &strings(&item["title"]).join(" "),
        &strings(&item["description"]).join("\n\n"),
    )?;
    if let Some(mut cover) = Media::new(
        &format!("https://archive.org/services/img/{id}"),
        &["archive.org"],
    ) {
        cover.alt = preview.title.clone();
        preview.media.push(cover);
    }
    Ok(preview)
}

fn flag(value: &Value) -> bool {
    !matches!(value, Value::Null | Value::Bool(false)) && !matches!(text(value), "false" | "0")
}
