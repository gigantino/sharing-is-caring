use super::{
    Client, Counts, Media, Preview, Result, array, cdn_url, count, first_json, http, size,
};
use serde_json::Value;
use url::Url;

const CDNS: &[&str] = &["tiktokcdn.com", "tiktokcdn-eu.com", "tiktokcdn-us.com"];
const MAX_PHOTOS: usize = 35;

pub(super) async fn fetch(client: &Client, id: &str) -> Result<Preview> {
    let url = Url::parse(&format!("https://www.tiktok.com/@/video/{id}"))
        .map_err(|_| "invalid TikTok post")?;
    let data = http::between(
        client,
        url,
        3000,
        b"\"webapp.video-detail\":",
        b"</script>",
        256 * 1024,
    )
    .await?
    .ok_or("missing TikTok data")?;
    preview(&data, id).ok_or("no public TikTok post")
}

fn preview(data: &str, id: &str) -> Option<Preview> {
    let detail: Value = first_json(data)?;
    let post = &detail["itemInfo"]["itemStruct"];
    if detail["statusCode"] != 0
        || post["id"] != id
        || post["privateItem"] == true
        || post["secret"] == true
    {
        return None;
    }
    let author = &post["author"];
    let username = author["uniqueId"].as_str().filter(|s| !s.is_empty())?;
    let photos = &post["imagePost"];
    let mut media: Vec<Media> = array(&photos["images"])
        .take(MAX_PHOTOS)
        .filter_map(photo)
        .collect();
    if photos.is_null() {
        media.extend(cover(&post["video"], username));
    }
    let text = [&photos["title"], &post["desc"]]
        .into_iter()
        .filter_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()))
        .collect::<Vec<_>>()
        .join("\n\n");
    if text.is_empty() && media.is_empty() {
        return None;
    }
    let stat = |key: &str| count(&post["statsV2"][key]).or_else(|| count(&post["stats"][key]));
    Some(Preview {
        avatar: author["avatarThumb"]
            .as_str()
            .and_then(|v| cdn_url(v, CDNS)),
        published: count(&post["createTime"]).and_then(|t| i64::try_from(t).ok()),
        text,
        language: post["textLanguage"]
            .as_str()
            .filter(|s| s.len() == 2 && *s != "un")
            .map(str::to_owned),
        media,
        counts: Counts {
            likes: stat("diggCount"),
            replies: stat("commentCount"),
            reposts: stat("shareCount"),
            bookmarks: stat("collectCount"),
            views: stat("playCount"),
            ..Counts::default()
        },
        ..Preview::author(author["nickname"].as_str(), username)
    })
}

fn photo(image: &Value) -> Option<Media> {
    let mut item =
        array(&image["imageURL"]["urlList"]).find_map(|url| Media::new(url.as_str()?, CDNS))?;
    item.dimensions = size(&image["imageWidth"], &image["imageHeight"]);
    Some(item)
}

fn cover(video: &Value, username: &str) -> Option<Media> {
    let mut item = ["cover", "originCover"]
        .iter()
        .find_map(|key| Media::new(video[*key].as_str()?, CDNS))?;
    item.dimensions = size(&video["width"], &video["height"]);
    item.alt = format!("Video by @{username}");
    Some(item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn detail(post: Value) -> String {
        format!(
            "{},\"webapp.a-b\":{{}}}}}}",
            json!({"statusCode": 0, "itemInfo": {"itemStruct": post}})
        )
    }

    fn video() -> Value {
        json!({
            "id": "123", "desc": "Guess the name #dogs", "createTime": "1564234358", "textLanguage": "en",
            "author": {"uniqueId": "scout2015", "nickname": "Scout & Suki",
                "avatarThumb": "https://p16-common-sign.tiktokcdn-eu.com/avatar.jpeg?x=1"},
            "video": {"width": 576, "height": 1024, "cover": "https://p16.tiktokcdn-us.com/cover.image?x=1",
                "playAddr": "https://v16-webapp-prime.tiktok.com/video.mp4"},
            "stats": {"diggCount": 1, "commentCount": 5615},
            "statsV2": {"diggCount": "35500", "shareCount": "2252", "playCount": "161500", "collectCount": "669"}
        })
    }

    #[test]
    fn videos_show_the_cover_because_the_file_needs_a_session() {
        let p = preview(&detail(video()), "123").unwrap();
        assert_eq!(p.title, "Scout & Suki");
        assert_eq!(p.handle.as_deref(), Some("@scout2015"));
        assert_eq!(p.text, "Guess the name #dogs");
        assert_eq!(p.language.as_deref(), Some("en"));
        assert_eq!(p.published, Some(1564234358));
        assert!(p.avatar.is_some());
        assert_eq!(p.media.len(), 1);
        assert_eq!(
            p.media[0].image,
            "https://p16.tiktokcdn-us.com/cover.image?x=1"
        );
        assert_eq!(p.media[0].dimensions, Some((576, 1024)));
        assert_eq!(p.media[0].alt, "Video by @scout2015");
        assert!(p.media[0].video.is_none());
        assert_eq!(p.counts.likes, Some(35500));
        assert_eq!(p.counts.replies, Some(5615));
        assert_eq!(p.counts.reposts, Some(2252));
        assert_eq!(p.counts.bookmarks, Some(669));
        assert_eq!(p.counts.views, Some(161500));
    }

    #[test]
    fn photo_posts_keep_every_image_from_the_cdn_in_order() {
        let mut post = video();
        post["desc"] = json!("");
        post["textLanguage"] = json!("un");
        post["imagePost"] = json!({"title": "Matchday", "images": [
            {"imageURL": {"urlList": ["https://p16.tiktokcdn-eu.com/a.jpeg"]}, "imageWidth": 1290, "imageHeight": 824},
            {"imageURL": {"urlList": ["https://evil.test/b.jpeg"]}},
            {"imageURL": {"urlList": ["https://evil.test/c.jpeg", "https://p19.tiktokcdn.com/c.jpeg"]}}
        ]});
        let p = preview(&detail(post), "123").unwrap();
        assert_eq!(p.text, "Matchday");
        assert!(p.language.is_none());
        let images: Vec<_> = p.media.iter().map(|m| m.image.as_str()).collect();
        assert_eq!(
            images,
            [
                "https://p16.tiktokcdn-eu.com/a.jpeg",
                "https://p19.tiktokcdn.com/c.jpeg"
            ]
        );
        assert_eq!(p.media[0].dimensions, Some((1290, 824)));
    }

    #[test]
    fn missing_private_and_mismatched_posts_have_no_preview() {
        assert!(
            preview(
                r#"{"statusCode":10204,"statusMsg":"item doesn't exist"}"#,
                "123"
            )
            .is_none()
        );
        assert!(preview("<html>", "123").is_none());
        assert!(preview(&detail(video()), "124").is_none());
        for key in ["privateItem", "secret"] {
            let mut post = video();
            post[key] = json!(true);
            assert!(preview(&detail(post), "123").is_none(), "{key}");
        }
    }
}
