use super::{Client, Media, Preview, Result, array, get_json, html, http};
use crate::link::playback_time;
use serde_json::Value;
use url::Url;

pub(super) async fn fetch(client: &Client, path: &str) -> Result<Preview> {
    let target = format!("https://soundcloud.com/{path}");
    let params = [("format", "json"), ("url", target.as_str())];
    let metadata = get_json(client, "https://soundcloud.com/oembed", &params);
    let details = http::between(
        client,
        Url::parse(&target).map_err(|_| "invalid track")?,
        1100,
        b"window.__sc_hydration = ",
        b";</script>",
        256 * 1024,
    );
    let (metadata, details) = futures_util::future::join(metadata, details).await;
    preview(&metadata?, &target, details.ok().flatten().as_deref()).ok_or("missing track")
}

fn label(target: &str, hydration: Option<&str>) -> String {
    let playlist = target.contains("/sets/");
    let source = if playlist { "playlist" } else { "sound" };
    let data = hydration
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .unwrap_or_default();
    let item = array(&data)
        .find(|node| {
            node["hydratable"] == source
                && node["data"]["permalink_url"] == target
                && node["data"]["sharing"] == "public"
        })
        .map(|node| &node["data"]);
    let mut fields = vec![
        match item {
            Some(track) if playlist && track["is_album"] == true => "Album",
            _ if playlist => "Playlist",
            _ => "Track",
        }
        .to_owned(),
    ];
    if let Some(item) = item {
        if playlist && let Some(n) = item["track_count"].as_u64() {
            fields.push(format!("{n} {}", if n == 1 { "track" } else { "tracks" }));
        }
        if let Some(ms) = item["full_duration"]
            .as_u64()
            .or_else(|| item["duration"].as_u64())
            && let Ok(seconds) = u32::try_from(ms / 1000)
            && seconds > 0
        {
            fields.push(playback_time(seconds));
        }
    }
    fields.join(" · ")
}

fn preview(data: &Value, target: &str, hydration: Option<&str>) -> Option<Preview> {
    let raw = data["title"].as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    let mut artist = data["author_name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut title = artist
        .and_then(|s| raw.strip_suffix(&format!(" by {s}")))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw);
    if let Some((credit, track)) = title.split_once(" - ")
        && !track.trim().is_empty()
        && artist.is_some_and(|s| {
            s == credit
                || credit
                    .strip_prefix(s)
                    .is_some_and(|tail| tail.starts_with(" & "))
        })
    {
        title = track.trim();
        artist = Some(credit);
    }
    let text = data["description"]
        .as_str()
        .map(html::plain_text)
        .filter(|s| s != title && Some(s.as_str()) != artist && s.len() <= 150)
        .filter(|s| linkify::LinkFinder::new().links(s).next().is_none())
        .unwrap_or_default();
    let image = data["thumbnail_url"].as_str().and_then(|url| {
        let mut item = Media::new(url, &["sndcdn.com"])?;
        item.alt = title.to_owned();
        Some(item)
    });
    Some(Preview {
        title: title.into(),
        handle: artist.map(str::to_owned),
        text,
        music: Some(label(target, hydration)),
        media: image.into_iter().collect(),
        ..Preview::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn track_uses_title_artist_and_public_artwork() {
        let data = json!({
            "title": "Flickermood by Forss", "author_name": " Forss ",
            "description": "<p>From&nbsp;the <a href='url'>album</a></p> Soulhack",
            "thumbnail_url": "https://i1.sndcdn.com/art.jpg"
        });
        let item = preview(&data, "https://soundcloud.com/forss/flickermood", None).unwrap();
        assert_eq!(item.title, "Flickermood");
        assert_eq!(item.handle.as_deref(), Some("Forss"));
        assert_eq!(item.text, "From the album Soulhack");
        assert_eq!(item.media[0].image, "https://i1.sndcdn.com/art.jpg");
        assert_eq!(item.media[0].alt, "Flickermood");
        assert_eq!(item.music.as_deref(), Some("Track"));

        let playlist = preview(&json!({"title":"Set by Guest", "author_name":"Host", "description":"Set by Guest", "thumbnail_url":"https://evil.test/image"}), "https://soundcloud.com/host/sets/set", None).unwrap();
        assert_eq!(playlist.title, "Set by Guest");
        assert!(playlist.text.is_empty() && playlist.media.is_empty());
        let unnamed = preview(&json!({"title":"Mix", "thumbnail_url":"https://soundcloud.com/images/fb_placeholder.png"}),"https://soundcloud.com/host/mix",None).unwrap();
        assert_eq!(unnamed.title, "Mix");
        assert!(unnamed.text.is_empty() && unnamed.media.is_empty());
        assert!(
            preview(
                &json!({"title":" "}),
                "https://soundcloud.com/host/mix",
                None
            )
            .is_none()
        );
    }

    #[test]
    fn details_must_match_public_item() {
        let url = "https://soundcloud.com/forss/sets/soulhack";
        let data = json!([{"hydratable":"playlist","data":{
            "permalink_url":url, "sharing":"public", "is_album":true, "track_count":11, "duration":3247119
        }}]).to_string();
        assert_eq!(label(url, Some(&data)), "Album · 11 tracks · 54:07");
        for bad in [
            "{".into(),
            data.replace("soulhack", "other"),
            data.replace("public", "private"),
            data.replace("playlist", "sound"),
        ] {
            assert_eq!(label(url, Some(&bad)), "Playlist");
        }
    }
}
