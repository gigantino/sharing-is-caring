use super::*;
use serde_json::Value;

fn gallery() -> Preview {
    Preview {
        title: "Sam </script><script>".into(),
        text: "\"A & B\" 🦀".into(),
        media: (0..10)
            .map(|i| Media {
                image: format!("https://s.fbcdn.net/{i}.jpg?{}", "a".repeat(610)),
                video: None,
                dimensions: Some((300, 400)),
                alt: String::new(),
            })
            .collect(),
        ..Preview::default()
    }
}

fn component_from(html: &str) -> Value {
    let data = html
        .split_once(r#"type="application/json">"#)
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    assert!(data.len() <= 3000);
    assert!(!data.contains("Open on "));
    serde_json::from_str(data).unwrap()
}

fn gallery_items(doc: &Value) -> &Value {
    &doc["component"]["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|part| part["type"] == 12)
        .unwrap()["items"]
}

#[test]
fn counts_appear_in_both_previews_only_when_provided() {
    let link = Link::parse("/r/code").unwrap();
    let mut preview = gallery();
    preview.media.clear();
    let html = page(&link, &preview, None);
    assert_eq!(
        component_from(&html)["component"]["components"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    preview.counts = Counts {
        likes: Some(12_345_678),
        replies: Some(1),
        views: Some(0),
        ..Counts::default()
    };
    let html = page(&link, &preview, None);
    let line = "12,345,678 likes · 1 comment · 0 views";
    assert!(html.contains(&format!("\n\n{line}\"")));
    let doc = component_from(&html);
    assert_eq!(
        doc["component"]["components"][2]["content"],
        "-# **12.3M** likes · **1** comment · **0** views"
    );
    assert!(!html.contains("reposts"));
    assert_eq!(
        counts_line(&Post::X("20".into()), &preview.counts, exact),
        "12,345,678 likes · 1 reply · 0 views"
    );
}

#[test]
fn fits_ten_items_with_short_urls_and_escapes_markup() {
    let mut p = gallery();
    p.text.push_str(&"🦀".repeat(2000));
    p.counts.likes = Some(1000);
    let html = page(&Link::parse("/p/code").unwrap(), &p, Some("https://s.test"));
    assert_eq!(html.matches("<script").count(), 1);
    assert!(html.contains("&quot;A &amp; B&quot;"));
    let doc = component_from(&html);
    let items = gallery_items(&doc);
    assert_eq!(items.as_array().unwrap().len(), 10);
    assert_eq!(
        items[9]["media"]["url"],
        "https://s.test/media/instagram/code/9.jpg"
    );
}

#[test]
fn oversized_unicode_and_long_urls_still_fit() {
    let mut p = gallery();
    p.text = "🦀".repeat(2000);
    let html = page(&Link::parse("/p/code").unwrap(), &p, None);
    let doc = component_from(&html);
    assert!(gallery_items(&doc).as_array().unwrap().len() >= 3);
}

#[test]
fn single_selected_video_and_poster() {
    let mut p = gallery();
    p.media[1].video = Some("https://s.fbcdn.net/video.mp4?a=1&b=2".into());
    let html = page(&Link::parse("/p/code?img_index=2").unwrap(), &p, None);
    assert!(html.contains("video.mp4?a=1&amp;b=2"));
    assert!(html.contains("1.jpg"));
    assert!(!html.contains("0.jpg"));
    assert!(html.contains("video/mp4"));
    let doc = component_from(&html);
    let parts = &doc["component"]["components"];
    assert!(
        parts[0]["content"]
            .as_str()
            .unwrap()
            .contains("/p/code/?img_index=2)")
    );
    assert_eq!(
        parts[2]["items"][0]["media"]["url"],
        "https://s.fbcdn.net/video.mp4?a=1&b=2"
    );
}

#[test]
fn text_keeps_whole_words_and_emoji() {
    assert_eq!(excerpt("one two three four", 12, 3), "one two…");
    assert_eq!(excerpt("👩‍🔬👩‍🔬", 19, 3), "👩‍🔬…");
    assert_eq!(excerpt("one\n\ntwo\nthree", 80, 3), "one\n\ntwo…");
    assert_eq!(excerpt("¡Hola! 👋", 20, 1), "¡Hola! 👋");
}

#[test]
fn text_posts_keep_the_body_and_escape_user_markup() {
    let p = Preview {
        title: "Sam](https://example.com)".into(),
        text: "One **two**\n".repeat(7) + "Three",
        ..Preview::default()
    };
    let html = page(&Link::parse("/x/20").unwrap(), &p, None);
    let doc = component_from(&html);
    let parts = &doc["component"]["components"];
    assert!(parts[0]["content"].as_str().unwrap().contains(r"Sam\]("));
    assert_eq!(
        parts[1]["content"],
        "One \\*\\*two\\*\\*\n".repeat(7) + "Three"
    );
}

#[test]
fn long_caption_reserves_room_for_counts_and_all_photos() {
    let mut p = gallery();
    p.avatar = Some(format!("https://s.fbcdn.net/{}.jpg", "a".repeat(500)));
    p.text = "A photo of a family 👨‍👨‍👧‍👦. ".repeat(100);
    for item in &mut p.media {
        item.alt = "An accessible gallery description. ".repeat(100);
    }
    p.counts.likes = Some(999_999);
    let link = Link::parse("/p/code").unwrap();
    let html = page(&link, &p, Some("https://sharing.sh"));
    let description = html
        .split_once(r#"property="og:description" content=""#)
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert!(description.len() <= 350);
    assert!(description.ends_with("…\n\n999,999 likes"));
    let doc = component_from(&html);
    let parts = &doc["component"]["components"];
    let caption = parts[0]["components"][1]["content"].as_str().unwrap();
    assert!(caption.ends_with("… [more](https://www.instagram.com/p/code/)"));
    assert_eq!(parts[1]["items"].as_array().unwrap().len(), 10);
    assert!(
        parts[1]["items"][9]["description"]
            .as_str()
            .unwrap()
            .starts_with("An accessible")
    );
    assert_eq!(parts[2]["content"], "-# **1M** likes");
}

#[test]
fn keeps_primary_media_when_metadata_exceeds_the_budget() {
    let mut p = gallery();
    p.media.truncate(1);
    p.media[0].image.push_str(&"b".repeat(900));
    p.avatar = Some(format!("https://s.fbcdn.net/{}.jpg", "a".repeat(2000)));
    p.media[0].alt = "</script>".repeat(1000);
    let html = page(&Link::parse("/p/code").unwrap(), &p, None);
    let doc = component_from(&html);
    assert_eq!(gallery_items(&doc)[0]["media"]["url"], p.media[0].image);
    assert_eq!(html.matches("<script").count(), 1);
}

#[test]
fn media_uses_the_lead_paragraph_only_when_the_caption_is_long() {
    let mut p = gallery();
    let link = Link::parse("/p/code?i=1").unwrap();
    p.text = "We won! 🏆\n\nThanks team".into();
    let short = component_from(&page(&link, &p, None));
    assert_eq!(short["component"]["components"][1]["content"], p.text);
    p.text.push_str(&" ❤️".repeat(200));
    let long = component_from(&page(&link, &p, None));
    assert_eq!(
        long["component"]["components"][1]["content"],
        "We won! 🏆 [more](https://www.instagram.com/p/code/?img_index=1)"
    );
}
