use super::{
    Client, Counts, Media, Preview, Result, count, dimensions, first_json, get_json, http, size,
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
    let watch = http::between(
        client,
        Url::parse(&url).unwrap(),
        1800,
        b"ytInitialPlayerResponse = ",
        b"</script>",
        512 * 1024,
    );
    let (data, page) = futures_util::future::join(metadata, watch).await;
    let data = data?;
    let mut image = data["thumbnail_url"]
        .as_str()
        .and_then(|raw| Media::new(raw, &["ytimg.com"]))
        .ok_or("missing thumbnail")?;
    image.dimensions = size(&data["thumbnail_width"], &data["thumbnail_height"]);
    let (counts, description) = page
        .ok()
        .flatten()
        .and_then(|json| public_details(&json, id))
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

#[derive(Deserialize)]
struct Player {
    #[serde(rename = "videoDetails")]
    details: Details,
    #[serde(default)]
    microformat: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Details {
    video_id: String,
    #[serde(default)]
    view_count: Value,
    #[serde(default)]
    short_description: Value,
}

fn public_details(json: &str, id: &str) -> Option<(Counts, String)> {
    let player = first_json::<Player>(json)?;
    let details = player.details;
    if details.video_id != id {
        return None;
    }
    let metadata = &player.microformat["playerMicroformatRenderer"];
    let counts = Counts {
        likes: count(&metadata["likeCount"]),
        views: count(&details.view_count).or_else(|| count(&metadata["viewCount"])),
        ..Counts::default()
    };
    let description = match details.short_description {
        Value::String(text) => text,
        _ => String::new(),
    };
    Some((counts, description))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_public_microformat_views_without_inventing_hidden_likes() {
        let json = r#"{
            "videoDetails":{"videoId":"jNQXAC9IVRw"},
            "microformat":{"playerMicroformatRenderer":{"viewCount":1234}}
        };"#;
        let (counts, _) = public_details(json, "jNQXAC9IVRw").unwrap();
        assert_eq!(counts.views, Some(1234));
        assert_eq!(counts.likes, None);
    }

    #[test]
    fn public_player_counts_belong_to_the_requested_video() {
        let json = r#"{
            "videoDetails":{"videoId":"jNQXAC9IVRw","viewCount":"12000","shortDescription":"Link https://example.org"},
            "microformat":{"playerMicroformatRenderer":{"likeCount":"123"}}
        }; otherScript();"#;
        let (counts, description) = public_details(json, "jNQXAC9IVRw").unwrap();
        assert_eq!(description, "Link https://example.org");
        assert_eq!(counts.likes, Some(123));
        assert_eq!(counts.views, Some(12000));
        assert_eq!(counts.replies, None);
        assert!(public_details(json, "other").is_none());
        assert!(public_details("Consent required", "jNQXAC9IVRw").is_none());
    }

    #[test]
    fn missing_player_fields_do_not_hide_public_views() {
        for json in [
            r#"{"videoDetails":{"videoId":"id","viewCount":123,"shortDescription":null}}"#,
            r#"{"videoDetails":{"videoId":"id","viewCount":"123","shortDescription":42},"microformat":null}"#,
            r#"{"videoDetails":{"videoId":"id","viewCount":"123"},"microformat":false}"#,
            r#"{"videoDetails":{"videoId":"id","viewCount":"123"},"microformat":[]}"#,
        ] {
            let (counts, description) = public_details(json, "id").unwrap();
            assert_eq!(counts.views, Some(123));
            assert_eq!(counts.likes, None);
            assert!(description.is_empty());
        }
    }

    #[test]
    fn skips_unused_player_fields_and_ignores_invalid_counts() {
        let json = serde_json::json!({
            "videoDetails": {"videoId":"id", "viewCount":"hidden", "thumbnail":["x".repeat(100_000)]},
            "microformat": {"playerMicroformatRenderer":{
                "availableCountries": vec!["US"; 10000], "viewCount":"321", "likeCount":42
            }}
        });
        let (counts, _) = public_details(&json.to_string(), "id").unwrap();
        assert_eq!(counts.views, Some(321));
        assert_eq!(counts.likes, Some(42));
        let (counts, _) = public_details(
            r#"{"videoDetails":{"videoId":"id","viewCount":null},
            "microformat":{"playerMicroformatRenderer":{"likeCount":"hidden"}}}"#,
            "id",
        )
        .unwrap();
        assert_eq!(counts.views, None);
        assert_eq!(counts.likes, None);
    }
}
