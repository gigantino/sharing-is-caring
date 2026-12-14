use super::{Client, Media, Preview, Result, http::get};
use crate::link::Share;
use scraper::{Html, Selector};
use serde::Deserialize;
use url::Url;

pub(super) async fn fetch(client: &Client, kind: Share, id: &str) -> Result<Preview> {
    let source = if kind == Share::Thread {
        // The public share page itself only says "Check out this chat".
        format!("https://chatgpt.com/backend-api/wham/shared_threads/{id}")
    } else {
        kind.url(id)
    };
    let url = Url::parse(&source).map_err(|_| "invalid share")?;
    let data = get(client, url.clone()).await?;
    if kind == Share::Thread {
        return thread(&data).ok_or("missing shared chat");
    }
    page(&data, kind, &url).ok_or("no public preview")
}

#[derive(Deserialize)]
struct Thread {
    title: String,
    turns: Vec<Turn>,
}

#[derive(Deserialize)]
struct Turn {
    items: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    #[serde(rename = "type")]
    kind: String,
    phase: Option<String>,
    text: Option<String>,
}

fn thread(data: &str) -> Option<Preview> {
    let thread = serde_json::from_str::<Thread>(data).ok()?;
    // Only the first published answer. Skip user messages, progress, files and tools.
    let answer = thread
        .turns
        .first()?
        .items
        .iter()
        .rev()
        .filter(|item| {
            item.kind == "agentMessage"
                && matches!(item.phase.as_deref(), None | Some("final_answer"))
        })
        .find_map(|item| {
            item.text
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        });
    let title = thread.title.trim();
    if title.is_empty() {
        return None;
    }
    Some(Preview {
        title: crate::render::excerpt(title, 256, 1),
        text: crate::render::excerpt(answer.unwrap_or_default(), 520, 6),
        ..Preview::default()
    })
}

fn page(data: &str, kind: Share, url: &Url) -> Option<Preview> {
    // Even a small Canvas can ship almost a megabyte of scripts after the head.
    let head = data.split_once("</head>").map_or(data, |(head, _)| head);
    let doc = Html::parse_fragment(&head[..head.floor_char_boundary(32768)]);
    let selector = Selector::parse("meta[content]").unwrap();
    let meta = |name| {
        doc.select(&selector).find_map(|el| {
            let key = el.attr("property").or_else(|| el.attr("name"))?;
            let value = el.attr("content")?.trim();
            (key == name && !value.is_empty()).then_some(value)
        })
    };
    let fallback = Selector::parse("title").unwrap();
    let title = meta("og:title")
        .or_else(|| doc.select(&fallback).next()?.text().next())?
        .trim();
    let title = title.strip_prefix("ChatGPT - ").unwrap_or(title);
    if matches!(
        title,
        "" | "ChatGPT" | "Claude" | "Claude Artifact" | "Shared chat" | "Check out this chat"
    ) {
        return None;
    }
    let text = meta("og:description")
        .or_else(|| meta("description"))
        .filter(|s| *s != "Shared via ChatGPT" && *s != title)
        .unwrap_or_default();
    let image = meta("og:image").and_then(|raw| {
        let image = url.join(raw).ok()?;
        let domain = match kind {
            Share::Artifact | Share::PublishedArtifact => "frame.claudeusercontent.com",
            Share::Site if image.origin() == url.origin() => url.domain()?,
            _ => return None,
        };
        let mut item = Media::new(image.as_str(), &[domain])?;
        item.alt = crate::render::excerpt(meta("og:image:alt").unwrap_or(title), 256, 2);
        Some(item)
    });
    Some(Preview {
        title: crate::render::excerpt(title, 256, 1),
        text: crate::render::excerpt(text, 1000, 10),
        media: image.into_iter().collect(),
        ..Preview::default()
    })
}
