use super::{
    Client, Counts, Media, Preview, Result, count, dimensions, get_json, http::get_for, size,
};
use serde::Deserialize;
use serde_json::Value;
use url::Url;

pub async fn fetch(client: &Client, id: &str) -> Result<Preview> {
    let url = format!("https://www.youtube.com/watch?v={id}");
    let params = [
        ("url", url.as_str()),
        ("format", "json"),
        ("maxwidth", "960"),
        ("maxheight", "960"),
    ];
    let metadata = get_json(client, "https://www.youtube.com/oembed", &params);
    // Keep the lightweight oEmbed card if the public watch page is slow or unavailable.
    let watch = get_for(client, Url::parse(&url).unwrap(), 1800);
    let (data, page) = futures_util::future::join(metadata, watch).await;
    let data = data?;
    let mut image = data["thumbnail_url"]
        .as_str()
        .and_then(|raw| Media::new(raw, &["ytimg.com"]))
        .ok_or("missing thumbnail")?;
    image.dimensions = size(&data["thumbnail_width"], &data["thumbnail_height"]);
    let (counts, description) = page
        .ok()
        .and_then(|html| public_details(&html, id))
        .unwrap_or_default();
    let author = data["author_name"].as_str().unwrap_or_default();
    Ok(Preview {
        title: data["title"].as_str().ok_or("missing title")?.into(),
        text: format!("{author}\n\n{description}").trim().into(),
        media: vec![image],
        player_size: dimensions(&data),
        counts,
        ..Preview::default()
    })
}

// Skip the large streaming formats, captions and tracking sections of the player.
#[derive(Deserialize)]
struct Player {
    #[serde(rename = "videoDetails")]
    details: Value,
    #[serde(default)]
    microformat: Value,
}

fn public_details(html: &str, id: &str) -> Option<(Counts, String)> {
    let (_, tail) = html.split_once("ytInitialPlayerResponse = ")?;
    let player = serde_json::Deserializer::from_str(tail)
        .into_iter::<Player>()
        .next()?
        .ok()?;
    let details = &player.details;
    if details["videoId"] != id {
        return None;
    }
    let metadata = &player.microformat["playerMicroformatRenderer"];
    let counts = Counts {
        likes: count(&metadata["likeCount"]),
        views: count(&details["viewCount"]).or_else(|| count(&metadata["viewCount"])),
        ..Counts::default()
    };
    Some((
        counts,
        details["shortDescription"]
            .as_str()
            .unwrap_or_default()
            .into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_public_microformat_views_without_inventing_hidden_likes() {
        let html = r#"ytInitialPlayerResponse = {
            "videoDetails":{"videoId":"jNQXAC9IVRw"},
            "microformat":{"playerMicroformatRenderer":{"viewCount":1234}}
        };"#;
        let (counts, _) = public_details(html, "jNQXAC9IVRw").unwrap();
        assert_eq!(counts.views, Some(1234));
        assert_eq!(counts.likes, None);
    }

    #[test]
    fn public_player_counts_belong_to_the_requested_video() {
        let html = r#"<script>var ytInitialPlayerResponse = {
            "videoDetails":{"videoId":"jNQXAC9IVRw","viewCount":"12000","shortDescription":"Link https://example.org"},
            "microformat":{"playerMicroformatRenderer":{"likeCount":"123"}}
        };</script>"#;
        let (counts, description) = public_details(html, "jNQXAC9IVRw").unwrap();
        assert_eq!(description, "Link https://example.org");
        assert_eq!(counts.likes, Some(123));
        assert_eq!(counts.views, Some(12000));
        assert_eq!(counts.replies, None);
        assert!(public_details(html, "other").is_none());
        assert!(public_details("Consent required", "jNQXAC9IVRw").is_none());
    }
}
