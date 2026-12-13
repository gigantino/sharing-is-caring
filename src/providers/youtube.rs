use super::{Counts, Media, Preview, Result, get, get_json, size};
use reqwest::{Client, Url};
use serde_json::Value;
use std::time::Duration;

pub async fn fetch(client: &Client, id: &str) -> Result<Preview> {
    let url = format!("https://www.youtube.com/watch?v={id}");
    let params = [("url", url.as_str()), ("format", "json")];
    let metadata = get_json(client, "https://www.youtube.com/oembed", &params);
    // Keep the lightweight oEmbed card if the public watch page is slow or unavailable.
    let watch = tokio::time::timeout(
        Duration::from_millis(1200),
        get(client, Url::parse(&url).unwrap()),
    );
    let (data, page) = tokio::join!(metadata, watch);
    let data = data?;
    let mut image = data["thumbnail_url"]
        .as_str()
        .and_then(|raw| Media::new(raw, &["ytimg.com"]))
        .ok_or("missing thumbnail")?;
    image.dimensions = size(&data["thumbnail_width"], &data["thumbnail_height"]);
    let counts = match page {
        Ok(Ok(html)) => public_counts(&html, id).unwrap_or_default(),
        _ => Counts::default(),
    };
    Ok(Preview {
        title: data["title"].as_str().ok_or("missing title")?.into(),
        text: data["author_name"].as_str().unwrap_or_default().into(),
        media: vec![image],
        counts,
    })
}

fn public_counts(html: &str, id: &str) -> Option<Counts> {
    let (_, tail) = html.split_once("ytInitialPlayerResponse = ")?;
    let player = serde_json::Deserializer::from_str(tail)
        .into_iter::<Value>()
        .next()?
        .ok()?;
    let details = &player["videoDetails"];
    if details["videoId"] != id {
        return None;
    }
    let metadata = &player["microformat"]["playerMicroformatRenderer"];
    Some(Counts {
        likes: metadata["likeCount"].as_str().and_then(|s| s.parse().ok()),
        views: details["viewCount"].as_str().and_then(|s| s.parse().ok()),
        ..Counts::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_player_counts_belong_to_the_requested_video() {
        let html = r#"<script>var ytInitialPlayerResponse = {
            "videoDetails":{"videoId":"jNQXAC9IVRw","viewCount":"12000"},
            "microformat":{"playerMicroformatRenderer":{"likeCount":"123"}}
        };</script>"#;
        let counts = public_counts(html, "jNQXAC9IVRw").unwrap();
        assert_eq!(counts.likes, Some(123));
        assert_eq!(counts.views, Some(12000));
        assert_eq!(counts.replies, None);
        assert!(public_counts(html, "other").is_none());
        assert!(public_counts("Consent required", "jNQXAC9IVRw").is_none());
    }
}
