use super::{
    Client, Counts, Media, Preview, Result, array, count, get_json, html, http, timestamp,
};
use crate::link::{Link, Post, playback_time};
use crate::render::{date, excerpt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Details {
    pub summary: String,
    pub facts: String,
    pub credits: String,
    pub profile: Option<Profile>,
    pub track_count: Option<u64>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub url: String,
    pub followers: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Track {
    pub number: usize,
    pub title: String,
    pub artist: Option<String>,
    pub url: String,
    pub duration: Option<String>,
}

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

fn public(item: &Value) -> bool {
    item["sharing"] == "public" && item["public"] != false && item["secret_token"].is_null()
}

fn duration(item: &Value) -> Option<String> {
    ["full_duration", "duration"].iter().find_map(|field| {
        let seconds = u32::try_from(item[*field].as_u64()? / 1000).ok()?;
        (seconds > 0).then(|| playback_time(seconds))
    })
}

fn field(value: &Value) -> Option<&str> {
    let value = value.as_str()?.trim();
    (!value.is_empty() && !value.contains(char::is_control) && !value.contains("://"))
        .then_some(value)
}

fn artwork(item: &Value) -> Option<Media> {
    let url = item["artwork_url"].as_str()?;
    let mut image = Media::new(url, &["sndcdn.com"])?;
    if let Some(base) = image.image.strip_suffix("-large.jpg") {
        image.image = format!("{base}-t500x500.jpg");
    }
    Some(image)
}

fn song(item: &Value, number: usize, owner: Option<&str>) -> Option<Track> {
    if !public(item) {
        return None;
    }
    let url = item["permalink_url"].as_str()?;
    let link = Link::parse(url)?;
    if !matches!(link.post, Post::SoundCloud(ref path) if !path.contains("/sets/"))
        || link.original != url
        || link.start_seconds.is_some()
    {
        return None;
    }
    let mut title = field(&item["title"])?;
    let mut artist =
        field(&item["publisher_metadata"]["artist"]).or_else(|| field(&item["user"]["username"]));
    if let Some((credit, song)) = title.split_once(" - ")
        && Some(credit) == artist
        && !song.trim().is_empty()
    {
        if artist == owner {
            title = song.trim();
        } else {
            artist = None;
        }
    }
    let artist = artist.filter(|s| Some(*s) != owner);
    Some(Track {
        number,
        title: excerpt(title, 76, 1),
        artist: artist.map(|name| excerpt(name, 44, 1)),
        url: link.original,
        duration: duration(item),
    })
}

fn profile(user: &Value, target: &str) -> Option<Profile> {
    let url = user["permalink_url"].as_str()?;
    let path = target.strip_prefix("https://soundcloud.com/")?;
    if url != format!("https://soundcloud.com/{}", path.split_once('/')?.0) {
        return None;
    }
    Some(Profile {
        name: excerpt(field(&user["username"])?, 48, 1),
        url: url.into(),
        followers: count(&user["followers_count"])?,
    })
}

fn details(
    item: &Value,
    target: &str,
    artist: Option<&str>,
    title: &str,
    image: &mut Option<Media>,
) -> Details {
    let playlist = target.contains("/sets/");
    let kind = match item["set_type"].as_str() {
        Some("ep") if playlist => "EP",
        Some("single") if playlist => "Single",
        _ if !playlist => "Track",
        Some("album") => "Album",
        _ if item["is_album"] == true => "Album",
        _ => "Playlist",
    };
    let mut summary = vec![kind.to_owned()];
    let track_count = count(&item["track_count"]).filter(|_| playlist);
    if let Some(n) = track_count {
        summary.push(format!("{n} {}", if n == 1 { "track" } else { "tracks" }));
    }
    summary.extend(duration(item));
    let user = &item["user"];
    let uploader = field(&user["username"]);
    let distinct = |value: &&str| {
        ![artist, uploader, Some(title)]
            .into_iter()
            .flatten()
            .any(|s| s.eq_ignore_ascii_case(value))
    };
    let publisher = &item["publisher_metadata"];
    let mut facts = Vec::new();
    if let Some(album) = field(&publisher["album_title"]).filter(|s| !s.eq_ignore_ascii_case(title))
    {
        facts.push(format!("From {}", excerpt(album, 64, 1)));
    }
    if let Some(genre) = field(&item["genre"]).filter(distinct) {
        facts.push(excerpt(genre, 40, 1));
    }
    if let Some(bpm @ 1..=999) = count(&item["bpm"]) {
        facts.push(format!("{bpm} BPM"));
    }
    if publisher["explicit"] == true {
        facts.push("Explicit".into());
    }
    let mut credits = Vec::new();
    if let Some(day) = timestamp(&item["release_date"]).and_then(date) {
        credits.push(format!("Released {day}"));
    } else if let Some(day) = timestamp(&item["display_date"])
        .or_else(|| timestamp(&item["created_at"]))
        .and_then(date)
    {
        credits.push(format!("Posted {day}"));
    }
    if let Some(label) = field(&item["label_name"]) {
        credits.push(excerpt(label, 60, 1));
    }
    if let Some(writer) = field(&publisher["writer_composer"]).filter(distinct) {
        credits.push(format!("Written by {}", excerpt(writer, 70, 1)));
    }
    let mut tracks = Vec::new();
    if playlist {
        for (index, entry) in array(&item["tracks"]).enumerate() {
            if let Some(track) = song(entry, index + 1, artist) {
                if image.is_none()
                    && let Some(mut cover) = artwork(entry)
                {
                    cover.alt = track.title.clone();
                    *image = Some(cover);
                }
                tracks.push(track);
                if tracks.len() == 5 {
                    break;
                }
            }
        }
    }
    Details {
        summary: summary.join(" · "),
        facts: facts.join(" · "),
        credits: credits.join(" · "),
        profile: profile(user, target),
        track_count,
        tracks,
    }
}

fn description(data: &Value, title: &str, artist: Option<&str>) -> Option<String> {
    let raw = data["description"].as_str()?.trim();
    let mut links = linkify::LinkFinder::new();
    links.url_must_have_scheme(false);
    let has_link = |text: &str| {
        links.links(text).any(|link| {
            let token = link.as_str();
            token.contains(['/', '@', ':', '?', '#'])
                || token.starts_with("www.")
                || token.rsplit_once('.').is_some_and(|(_, suffix)| {
                    suffix.bytes().all(|c| c.is_ascii_lowercase())
                        || suffix.bytes().all(|c| c.is_ascii_uppercase())
                })
        })
    };
    let text = html::plain_text(raw);
    let text = if has_link(&text) {
        let first = html::plain_text(raw.lines().next()?);
        if first.ends_with(':') || has_link(&first) {
            return None;
        }
        first
    } else {
        text
    };
    (!text.is_empty() && text != title && Some(text.as_str()) != artist)
        .then(|| excerpt(&text, 210, 1))
}

fn preview(data: &Value, target: &str, hydration: Option<&str>) -> Option<Preview> {
    let raw = data["title"].as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    let source = if target.contains("/sets/") {
        "playlist"
    } else {
        "sound"
    };
    let page = hydration
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .unwrap_or_default();
    let item = array(&page)
        .find(|node| {
            node["hydratable"] == source
                && node["data"]["permalink_url"] == target
                && public(&node["data"])
        })
        .map_or(&Value::Null, |node| &node["data"]);
    let owner = field(&data["author_name"]);
    let mut artist = field(&item["publisher_metadata"]["artist"]).or(owner);
    let mut title = owner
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
    let mut image = data["thumbnail_url"]
        .as_str()
        .and_then(|url| Media::new(url, &["sndcdn.com"]))
        .or_else(|| artwork(item));
    if let Some(cover) = &mut image {
        cover.alt = title.to_owned();
    }
    let music = details(item, target, artist, title, &mut image);
    Some(Preview {
        title: title.into(),
        handle: artist.map(|name| excerpt(name, 256, 1)),
        text: description(data, title, artist).unwrap_or_default(),
        music: Some(Box::new(music)),
        fallback: item.is_null(),
        media: image.into_iter().collect(),
        counts: Counts {
            views: count(&item["playback_count"]),
            likes: count(&item["likes_count"]),
            replies: count(&item["comment_count"]),
            reposts: count(&item["reposts_count"]),
            ..Counts::default()
        },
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
        assert_eq!(item.music.unwrap().summary, "Track");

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
    fn dotted_credits_survive_promotional_links() {
        let caption = |text| description(&json!({"description":text}), "Song", None);
        let credit = "Mixed by Mr.Bill";
        assert_eq!(caption(credit).as_deref(), Some(credit));
        assert_eq!(
            caption("Mixed by Mr.Bill\nhttps://example.com").as_deref(),
            Some(credit)
        );
        for promo in [
            "example.com",
            "www.example.com",
            "bit.ly/Shop",
            "contact@example.com",
        ] {
            assert_eq!(caption(promo), None);
        }
    }

    #[test]
    fn details_must_match_public_item() {
        let url = "https://soundcloud.com/forss/sets/soulhack";
        let data = json!([{"hydratable":"playlist","data":{
            "permalink_url":url, "sharing":"public", "is_album":true, "track_count":11, "duration":3247119
        }}]).to_string();
        let metadata = json!({"title":"Soulhack","author_name":"Forss"});
        let album = |data: &str| preview(&metadata, url, Some(data)).unwrap();
        assert!(!album(&data).fallback);
        assert_eq!(
            album(&data).music.unwrap().summary,
            "Album · 11 tracks · 54:07"
        );
        for bad in [
            "{".into(),
            data.replace("soulhack", "other"),
            data.replace("public", "private"),
            data.replace("playlist", "sound"),
            data.replace(r#""public""#, r#""public", "secret_token": "s-link""#),
            data.replace(r#""public""#, r#""public", "public": false"#),
        ] {
            let post = album(&bad);
            assert!(post.fallback);
            assert_eq!(post.music.unwrap().summary, "Playlist");
        }
    }
}
