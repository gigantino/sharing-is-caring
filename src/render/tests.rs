use super::*;
use serde_json::Value;

fn page(link: &Link, preview: &Preview, origin: Option<&str>) -> String {
    super::page(link, preview, origin, Crawler::Discord, &[])
}

fn gallery() -> Preview {
    Preview {
        title: "Sam </script><script>".into(),
        text: "\"A & B\" 🦀".into(),
        media: (0..10)
            .map(|i| Media {
                image: format!("https://s.fbcdn.net/{i}.jpg?{}", "a".repeat(610)),
                dimensions: Some((300, 400)),
                ..Media::default()
            })
            .collect(),
        ..Preview::default()
    }
}

fn between<'a>(html: &'a str, start: &str, end: &str) -> &'a str {
    let (_, tail) = html.split_once(start).unwrap();
    tail.split_once(end).unwrap().0
}

fn component_from(html: &str) -> Value {
    let data = between(html, r#"type="application/json">"#, "</script>");
    assert!(data.len() <= 3000);
    assert!(!data.contains("Open on "));
    serde_json::from_str(data).unwrap()
}

fn parts(doc: &Value) -> &[Value] {
    doc["component"]["components"].as_array().unwrap()
}

fn content(doc: &Value, index: usize) -> &str {
    parts(doc)[index]["content"].as_str().unwrap()
}

fn gallery_items(doc: &Value) -> &Value {
    &parts(doc).iter().find(|part| part["type"] == 12).unwrap()["items"]
}

#[test]
fn soundcloud_keeps_the_artist_when_the_title_cannot_be_a_markdown_link() {
    let link = Link::parse("/sc/excision/track?t=83").unwrap();
    let preview = Preview {
        title: "Robo Kitty (VIP)".into(),
        handle: Some("Excision & Downlink".into()),
        music: Some(Box::new(crate::providers::soundcloud::Details {
            summary: "Track · 4:10".into(),
            ..Default::default()
        })),
        ..Preview::default()
    };
    let doc = component_from(&page(&link, &preview, None));
    assert_eq!(
        content(&doc, 0),
        "## Robo Kitty (VIP)\n-# Excision & Downlink · [Listen](https://soundcloud.com/excision/track#t=1:23) · Track · 4:10 · From 1:23 · SoundCloud"
    );
}

#[test]
fn reddit_links_the_subreddit_and_shows_the_post_title() {
    let link = Link::parse("/rd/173399").unwrap();
    let preview = Preview {
        title: "r/Physics".into(),
        text: "A photon".into(),
        ..Preview::default()
    };
    let html = page(&link, &preview, None);
    let doc = component_from(&html);
    assert!(html.contains("#ff4500"));
    assert_eq!(doc["component"]["accent_color"], 0xff4500);
    assert_eq!(
        content(&doc, 0),
        "## [r/Physics](https://www.reddit.com/comments/173399)\n-# Reddit"
    );
    assert_eq!(content(&doc, 1), "A photon");
    let slack = super::page(&link, &preview, None, Crawler::Slack, &[]);
    assert!(slack.contains(r#"og:site_name" content="r/Physics · Reddit""#));
    assert!(slack.contains(r#"og:title" content="A photon""#));
}

#[test]
fn slack_uses_selected_alt_text_and_escapes_the_headline_and_source() {
    let mut preview = gallery();
    preview.text.clear();
    preview.media[1].alt = r#"A "blue" boat & a gull"#.into();
    let link = Link::parse("/p/code?i=2").unwrap();
    let html = super::page(&link, &preview, None, Crawler::Slack, &[]);
    assert!(html.contains(r#"og:title" content="A &quot;blue&quot; boat &amp; a gull""#));
    assert!(html.contains(r#"twitter:image:alt" content="A &quot;blue&quot; boat &amp; a gull""#));
    assert!(html.contains("Sam &lt;/script&gt;&lt;script&gt; · Instagram"));
    assert!(!html.contains("<script"));
}

#[test]
fn slack_continues_long_captions_below_the_headline() {
    let post = Preview {
        title: "@sam".into(),
        text: "A new trail opens today.\n\nMeet us at the lake.\n\nBring boots.".into(),
        ..Preview::default()
    };
    let link = Link::parse("/p/code").unwrap();
    let html = super::page(&link, &post, None, Crawler::Slack, &[]);
    assert!(html.contains(r#"og:title" content="A new trail opens today.""#));
    assert!(html.contains("og:description\" content=\"Meet us at the lake.\n\nBring boots.\""));
}

#[test]
fn slack_names_the_author_and_shows_the_video_length_first() {
    let mut post = Preview {
        title: "Kit".into(),
        handle: Some("@kit".into()),
        text: "BLOOD".into(),
        media: vec![Media {
            image: "https://pbs.twimg.com/a.jpg".into(),
            seconds: Some(224),
            ..Media::default()
        }],
        ..Preview::default()
    };
    post.counts.likes = Some(2103);
    let link = Link::parse("/x/kit/20").unwrap();
    let html = super::page(&link, &post, None, Crawler::Slack, &[]);
    assert!(html.contains(r#"og:title" content="BLOOD""#));
    assert!(html.contains(r#"og:site_name" content="Kit (@kit) · X""#));
    assert!(html.contains(r#"og:description" content="3:44 video · 2.1K likes""#));
    let other = super::page(&link, &post, None, Crawler::OpenGraph, &[]);
    assert!(!other.contains("3:44"));
}

#[test]
fn slack_repeats_text_when_one_title_line_cannot_show_all_of_it() {
    let link = Link::parse("/x/sam/20").unwrap();
    let description = |text: &str| {
        let post = Preview {
            title: "@sam".into(),
            text: text.into(),
            ..Preview::default()
        };
        let html = super::page(&link, &post, None, Crawler::Slack, &[]);
        assert!(html.contains(&format!(r#"og:title" content="{text}""#)));
        between(&html, r#"og:description" content=""#, "\"").to_owned()
    };
    let long = format!("{}end", "word ".repeat(20));
    assert_eq!(description(&long), long);
    assert_eq!(description("A short post"), "");
}

#[test]
fn slack_reposts_identify_both_authors_and_keep_the_longer_text() {
    let post = Preview {
        title: "@sam".into(),
        quote: Some(Box::new(crate::providers::QuotedPost {
            url: "https://x.com/other/status/21".into(),
            repost: true,
            post: Preview {
                title: "@other".into(),
                text: format!("{} Done.", "🇪🇺".repeat(32)),
                ..Preview::default()
            },
        })),
        ..Preview::default()
    };
    let link = Link::parse("/x/sam/20").unwrap();
    let html = super::page(&link, &post, None, Crawler::Slack, &[]);
    assert!(html.contains(r#"og:site_name" content="Reposted by @sam · X""#));
    let title = between(&html, "<title>", "</title>");
    assert!(title.starts_with("@other: 🇪🇺"));
    assert!(title.ends_with("🇪🇺…"));
    assert!(title.len() <= slack::TITLE_BYTES);
    assert!(html.contains(&format!(
        r#"og:description" content="@other: {} Done.""#,
        "🇪🇺".repeat(32)
    )));
}

#[test]
fn counts_appear_in_both_previews_only_when_provided() {
    let link = Link::parse("/r/code").unwrap();
    let mut preview = gallery();
    preview.media.clear();
    let html = page(&link, &preview, None);
    assert_eq!(parts(&component_from(&html)).len(), 2);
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
    assert_eq!(content(&doc, 2), "-# 12.3M likes · 1 comment · 0 views");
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
fn long_bilingual_captions_keep_both_languages_links_and_the_gallery() {
    let mut preview = gallery();
    let url = "https://example.org/a_b?t=5&lang=en";
    preview.text = format!("{} {url}", "See this. ".repeat(350));
    let source = translation_source(&preview.text);
    assert!(source.len() <= 2000 && source.ends_with(url));
    let versions = [
        Some(source.replace("See this.", "Titta här.")),
        Some(source.replace("See this.", "Mira esto.")),
    ];
    let link = Link::parse("/sv,es/p/code").unwrap();
    let html = super::page(
        &link,
        &preview,
        Some("https://s.test"),
        Crawler::Discord,
        &versions,
    );
    let doc = component_from(&html);
    let body = content(&doc, 1);
    assert!(body.contains("Svenska\nTitta här."));
    assert!(body.contains("Español\nMira esto."));
    assert!(body.contains(&format!("<{url}>")));
    assert_eq!(body.matches("Read full post").count(), 1);
    assert_eq!(gallery_items(&doc).as_array().unwrap().len(), 10);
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
    assert!(content(&doc, 0).contains("/p/code/?img_index=2)"));
    assert_eq!(
        parts(&doc)[2]["items"][0]["media"]["url"],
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
fn discord_keeps_decorations_and_markup_outside_author_links() {
    let link = Link::parse("/b/a.test/xyz").unwrap();
    for (name, handle, expected) in [
        ("@_first__last_", None, "[@_first__last_](URL)\n-# Bluesky"),
        ("🎨김_민지🗜️𓅓", None, "🎨[김_민지](URL)🗜️𓅓\n-# Bluesky"),
        ("O’Neil Jr.", None, "[O’Neil Jr](URL).\n-# Bluesky"),
        ("A_B", Some("@a.test"), "[A_B](URL)\n-# @a.test · Bluesky"),
        (
            "A 🦋 B",
            Some("@one-two.test"),
            "A 🦋 B\n-# [@one-two.test](URL) · Bluesky",
        ),
        (
            "A [B] & C",
            Some("@a.test"),
            "A \\[B\\] & C\n-# [@a.test](URL) · Bluesky",
        ),
        ("🌱", Some("@bad](url)"), "🌱\n-# [Post](URL) · Bluesky"),
    ] {
        let preview = Preview {
            title: name.into(),
            handle: handle.map(str::to_owned),
            ..Preview::default()
        };
        let doc = component_from(&page(&link, &preview, None));
        let expected = expected.replace("URL", &link.original);
        assert_eq!(content(&doc, 0), format!("## {expected}"));
    }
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
    assert!(content(&doc, 0).contains(r"Sam\]("));
    assert_eq!(
        content(&doc, 1),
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
    let description = between(&html, r#"property="og:description" content=""#, "\"");
    assert!(description.len() <= 350);
    assert!(description.ends_with("…\n\n999,999 likes"));
    let doc = component_from(&html);
    let caption = content(&doc, 1);
    assert!(caption.len() > 800);
    assert!(caption.ends_with("… [Read full post](https://www.instagram.com/p/code/)"));
    let items = gallery_items(&doc);
    assert_eq!(items.as_array().unwrap().len(), 10);
    assert!(
        items[9]["description"]
            .as_str()
            .unwrap()
            .starts_with("An accessible")
    );
    assert_eq!(content(&doc, 3), "-# 1M likes");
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
fn media_keeps_multiple_paragraphs_and_full_unicode_captions() {
    let mut p = gallery();
    let link = Link::parse("/p/code?i=1").unwrap();
    p.text = "We won! 🏆\n\nThanks team".into();
    let short = component_from(&page(&link, &p, None));
    assert_eq!(content(&short, 1), p.text);
    p.text.push_str(&" ❤️".repeat(200));
    let long = component_from(&page(&link, &p, None));
    assert_eq!(content(&long, 1), p.text);
}

#[test]
fn over_budget_captions_keep_distinct_links_and_show_gallery_overflow() {
    let mut p = gallery();
    p.media.extend(gallery().media);
    let first = "https://example.org/a_b?key=one&ref=two#anchor";
    let last = "https://example.com/some_(link)";
    p.text = format!("{first} {} {first} {last}.", "a family 👩‍👩‍👧‍👦. ".repeat(500));
    let link = Link::parse("/p/code").unwrap();
    let doc = component_from(&page(&link, &p, Some("https://s.test")));
    let caption = content(&doc, 1);
    assert_eq!(caption.matches(first).count(), 1);
    assert!(caption.contains(last));
    assert!(caption.contains("[Read full post]"));
    assert_eq!(gallery_items(&doc).as_array().unwrap().len(), 10);
    assert_eq!(
        parts(&doc).last().unwrap()["content"],
        "[View all 20 items](https://www.instagram.com/p/code/)"
    );
}

#[test]
fn a_short_quoted_excerpt_keeps_its_own_read_more_link() {
    let post = Preview {
        title: "Sam".into(),
        text: "Outer post. ".repeat(310),
        quote: Some(Box::new(crate::providers::QuotedPost {
            url: "https://x.com/other/status/21".into(),
            repost: false,
            post: Preview {
                title: "Other".into(),
                text: "A short excerpt".into(),
                truncated: true,
                ..Preview::default()
            },
        })),
        ..Preview::default()
    };
    let html = page(&Link::parse("/x/sam/20").unwrap(), &post, None);
    let doc = component_from(&html);
    assert!(content(&doc, 1).ends_with("[Read full post](https://x.com/sam/status/20)"));
    assert!(
        content(&doc, 2)
            .ends_with("A short excerpt… [Read full post](https://x.com/other/status/21)")
    );
}

#[test]
fn x_urls_without_a_handle_use_the_preview_author_and_keep_the_post_id() {
    let link = Link::parse("https://x.com/i/status/20").unwrap();
    let mut preview = Preview {
        title: "@jack".into(),
        text: "Post".into(),
        truncated: true,
        ..Preview::default()
    };
    let html = page(&link, &preview, None);
    assert!(html.contains("[Read full post](https://x.com/jack/status/20)"));
    assert!(!html.contains("x.com/i/status/20"));
    preview.handle = Some("@jack/status/21".into());
    let html = page(&link, &preview, None);
    assert!(html.contains("[Read full post](https://x.com/i/status/20)"));
    let media = Link::parse("/x/jack/20/v1").unwrap();
    preview.handle = Some("@sam".into());
    assert!(page(&media, &preview, None).contains("https://x.com/jack/status/20/video/1"));
}

#[test]
fn source_truncation_is_visible_even_when_the_excerpt_fits() {
    let p = Preview {
        title: "Test".into(),
        text: "For the".into(),
        truncated: true,
        ..Preview::default()
    };
    let html = page(&Link::parse("/x/20").unwrap(), &p, None);
    assert!(html.contains(r#"property="og:description" content="For the…""#));
    let doc = component_from(&html);
    assert_eq!(
        content(&doc, 1),
        "For the… [Read full post](https://x.com/i/status/20)"
    );
}

#[test]
fn selected_instagram_item_uses_a_short_redirect_to_preserve_the_caption() {
    let mut p = gallery();
    p.media.extend(gallery().media);
    p.text = format!("{}\nwww.example.org/a_b", "A caption. ".repeat(210));
    let link = Link::parse("/p/code?i=20").unwrap();
    let html = page(&link, &p, Some("https://sharing.sh"));
    let doc = component_from(&html);
    let caption = content(&doc, 1);
    assert_eq!(
        caption,
        p.text
            .replace("www.example.org/a_b", "<https://www.example.org/a_b>")
    );
    assert!(html.contains("…\nhttps://www.example.org/a_b\""));
    let url = &gallery_items(&doc)[0]["media"]["url"];
    assert_eq!(url, "https://sharing.sh/media/instagram/code/19.jpg");
    let item = crate::MediaRequest::parse("code", "19.jpg").unwrap();
    assert_eq!(item.url(&p), Some(p.media[19].image.as_str()));
    assert!(!html.contains("View all"));
}

#[test]
fn json_and_markdown_escaping_still_leave_room_for_the_last_link() {
    let p = Preview {
        title: "Test".into(),
        text: format!("{} https://example.org/a_b#footer", "<**> ".repeat(1500)),
        ..Preview::default()
    };
    let doc = component_from(&page(&Link::parse("/x/20").unwrap(), &p, None));
    let caption = content(&doc, 1);
    assert!(caption.len() > 900);
    assert!(caption.ends_with("\n<https://example.org/a_b#footer>"));
}

#[test]
fn counts_are_text_for_every_gallery_size() {
    let link = Link::parse("/p/code").unwrap();
    let mut p = gallery();
    p.counts.likes = Some(10);
    p.counts.replies = Some(0);
    for size in (0..=10).rev() {
        p.media.truncate(size);
        let html = page(&link, &p, Some("https://s.test"));
        let doc = component_from(&html);
        let parts = parts(&doc);
        let stats = parts.last().unwrap();
        assert_eq!(stats["type"], 10);
        assert_eq!(stats["content"], "-# 10 likes · 0 comments");
        let items: usize = parts
            .iter()
            .filter_map(|p| p["items"].as_array())
            .map(Vec::len)
            .sum();
        assert_eq!(items, size);
        assert!(!html.contains("/stats/"));
    }
}

#[test]
fn compact_counts_carry_into_the_next_unit() {
    assert_eq!(compact(999), "999");
    assert_eq!(compact(1000), "1K");
    assert_eq!(compact(1550), "1.6K");
    assert_eq!(compact(999_999), "1M");
    assert_eq!(compact(u64::MAX), "18.4E");
}

#[test]
fn youtube_player_title_keeps_available_counts_within_discords_byte_limit() {
    let link = Link::parse("/jNQXAC9IVRw?t=5").unwrap();
    let mut p = Preview {
        title: "Me at the zoo".into(),
        ..Preview::default()
    };
    let title = |p: &Preview| {
        let html = page(&link, p, Some("https://s.test"));
        between(&html, r#"property="og:title" content=""#, "\"").to_owned()
    };
    assert_eq!(title(&p), "Me at the zoo");
    p.counts.likes = Some(0);
    assert_eq!(title(&p), "Me at the zoo · 0 likes");
    p.counts.views = Some(1);
    assert_eq!(title(&p), "Me at the zoo · 1 view · 0 likes");
    p.title = "📽️".repeat(12);
    p.counts.likes = Some(20_183_395);
    p.counts.views = Some(451_244_441);
    let shown = title(&p);
    assert!(shown.len() <= 70);
    assert!(shown.ends_with("📽️… · 451.2M views · 20.2M likes"));
}

#[test]
fn bilingual_player_keeps_the_titles_before_adding_counts() {
    let link = Link::parse("/sv,es/jNQXAC9IVRw?t=5").unwrap();
    let post = Preview {
        title: "Me at the zoo".into(),
        counts: Counts {
            views: Some(451_300_000),
            likes: Some(20_200_000),
            ..Counts::default()
        },
        ..Preview::default()
    };
    let versions = [
        Some("Jag på djurparken".into()),
        Some("Yo en el zoológico".into()),
    ];
    let html = super::page(&link, &post, None, Crawler::Discord, &versions);
    assert!(html.contains(
        r#"og:title" content="SV Jag på djurparken · ES Yo en el zoológico · 451.3M views""#
    ));
    assert!(html.contains("451,300,000 views · 20,200,000 likes"));
}

#[test]
fn full_caption_and_stats_can_use_the_entire_budget() {
    let link = Link::parse("/x/20").unwrap();
    let mut p = Preview {
        title: "Sam".into(),
        text: "a".into(),
        counts: Counts {
            likes: Some(20),
            ..Counts::default()
        },
        ..Preview::default()
    };
    let baseline = component_from(&page(&link, &p, None)).to_string().len();
    p.text.push_str(&"a".repeat(3000 - baseline));
    let doc = component_from(&page(&link, &p, Some("https://s.test")));
    assert_eq!(content(&doc, 1).len(), p.text.len());
    assert_eq!(content(&doc, 2), "-# 20 likes");
}
