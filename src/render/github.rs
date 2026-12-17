use super::{
    Crawler, Link, Metadata, Preview,
    caption::{Captions, markdown},
    discord::{MAX_BYTES, container, display},
    document, excerpt,
};
use crate::{
    link::{GitHub, github::Lines},
    providers::github::{Details, State},
};
use serde_json::json;
use std::fmt::Write;

mod code;
use code::Snippet;

fn selection(url: &str) -> Option<Lines> {
    let (_, anchor) = url.split_once('#')?;
    if anchor.starts_with("file-") {
        Lines::parse(&anchor[anchor.find("-L")? + 1..])
    } else {
        Lines::parse(anchor)
    }
}

fn label(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.len_utf8() < 4 && (c.is_alphanumeric() || " ._@/-'’".contains(c)))
}

pub(super) fn page(
    link: &Link,
    kind: GitHub,
    post: &Preview,
    details: &Details,
    crawler: Crawler,
) -> String {
    let (state, accent) = match details.state {
        Some(State::Open) => ("Open", 0x3fb950),
        Some(State::Draft) => ("Draft", 0x9198a1),
        Some(State::Closed) => ("Closed", 0xf85149),
        Some(State::Completed) => ("Completed", 0xab7df8),
        Some(State::Merged) => ("Merged", 0xab7df8),
        None if post.title.ends_with(".blood") => ("", 0xe54b63),
        None if post.title.ends_with(".rs") => ("", 0xdea584),
        None => ("", 0x4493f8),
    };
    let snippet = details
        .code
        .as_ref()
        .map(|code| {
            let budget = 2200usize
                .saturating_sub(link.original.len())
                .clamp(320, 1500);
            Snippet::new(code, &post.title, selection(&link.original), budget)
        })
        .unwrap_or_default();
    let mut facts = Vec::new();
    if !snippet.language.is_empty() {
        facts.push(snippet.language);
    }
    if !snippet.location.is_empty() {
        facts.push(&snippet.location);
    }
    if snippet.partial {
        facts.push("Excerpt");
    }
    facts.extend(details.facts.iter().map(String::as_str));
    let footer = facts.join(" · ");
    let context = excerpt(&details.context, 90, 1);
    let mut site = vec![];
    if !details.repo.is_empty() && kind != GitHub::Repository {
        site.push(details.repo.as_str());
    }
    if !context.is_empty() {
        site.push(context.as_str());
    }
    if !state.is_empty() {
        site.push(state);
    }
    if site.is_empty() {
        site.push("GitHub");
    }
    let mut title = post.title.clone();
    if let Some(author) = &post.handle {
        site.push(author);
    }
    if matches!(kind, GitHub::File | GitHub::Gist) && !snippet.location.is_empty() {
        write!(title, " · {}", snippet.location).unwrap();
    }
    let mut description = post.text.clone();
    if !snippet.text.is_empty() {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(&snippet.text);
    }
    if !footer.is_empty() && !matches!(kind, GitHub::File | GitHub::Gist) {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(&footer);
    }
    let card = Card {
        kind,
        post,
        details,
        context: &context,
        state,
        snippet: &snippet,
        footer: &footer,
        accent,
    };
    let component = (crawler == Crawler::Discord)
        .then(|| card.component(&link.original))
        .flatten();
    document(
        link,
        crawler,
        None,
        Metadata {
            site: &site.join(" · "),
            title: &excerpt(&title, if crawler == Crawler::Slack { 180 } else { 100 }, 1),
            description: &excerpt(
                &description,
                if crawler == Crawler::Slack { 900 } else { 500 },
                18,
            ),
            accent,
            player_title: None,
            player_size: None,
            media: &post.media,
            avatar: post
                .avatar
                .as_deref()
                .map(|url| (url, post.handle.as_deref().unwrap_or(&post.title))),
            component,
        },
    )
}

struct Card<'a> {
    kind: GitHub,
    post: &'a Preview,
    details: &'a Details,
    context: &'a str,
    state: &'a str,
    snippet: &'a Snippet,
    footer: &'a str,
    accent: u32,
}

impl Card<'_> {
    fn header(&self, url: &str) -> String {
        let repo = &self.details.repo;
        let title = &self.post.title;
        let mut top = Vec::new();
        if !repo.is_empty() && self.kind != GitHub::Repository {
            top.push(format!("[{repo}](https://github.com/{repo})"));
        }
        let heading = if matches!(
            self.kind,
            GitHub::File | GitHub::Directory | GitHub::Gist | GitHub::Repository | GitHub::Profile
        ) && label(title)
        {
            if !self.context.is_empty() {
                top.push(markdown(self.context));
            }
            format!("[{title}]({url})")
        } else {
            // Keep user-written issue titles, branch names and emoji out of
            // masked links. The stable number or a short noun links instead.
            if !self.context.is_empty()
                && self
                    .context
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " .#-_/·".contains(c))
            {
                top.push(format!("[{}]({url})", self.context));
            } else {
                if !self.context.is_empty() {
                    top.push(markdown(self.context));
                }
                top.push(format!("[GitHub]({url})"));
            }
            markdown(title)
        };
        let mut header = if top.is_empty() {
            String::new()
        } else {
            format!("-# {}\n", top.join(" · "))
        };
        write!(header, "## {heading}").unwrap();
        let mut byline = Vec::new();
        if !self.state.is_empty() {
            byline.push(self.state.to_owned());
        }
        if let Some(author) = &self.post.handle {
            byline.push(markdown(author));
        }
        if let Some(ts) = self.post.published {
            byline.push(format!("<t:{ts}:R>"));
        }
        if !byline.is_empty() {
            write!(header, "\n-# {}", byline.join(" · ")).unwrap();
        }
        header
    }

    fn component(&self, url: &str) -> Option<String> {
        let header = self.header(url);
        let mut footer = markdown(self.footer);
        if self.kind == GitHub::Pull && !url.contains('#') {
            if !footer.is_empty() {
                footer.push_str(" · ");
            }
            let base = url
                .strip_suffix("/commits")
                .or_else(|| url.strip_suffix("/checks"))
                .unwrap_or(url);
            write!(footer, "[Diff]({base}/files)").unwrap();
        }
        let text = (!self.post.text.is_empty()).then(|| Captions::new(self.post, &[]));
        let code = &self.snippet.text;
        let body = if code.contains("```") {
            // A Markdown example may contain its own fence. Preserve the
            // literal backticks without closing a block around untrusted text.
            markdown(code)
        } else if !code.is_empty() {
            format!("```{}\n{code}\n```", self.snippet.syntax)
        } else {
            String::new()
        };
        for compact in [false, true] {
            let heading = display(header.clone());
            let mut parts = vec![if !compact && let Some(url) = &self.post.avatar {
                json!({"type":9,"components":[heading],"accessory":{"type":11,"media":{"url":url}}})
            } else {
                heading
            }];
            if let Some(text) = &text {
                let content = if compact {
                    text.fit(500, url)?
                } else {
                    text.full().into_owned()
                };
                parts.push(display(content));
            }
            if !body.is_empty() {
                parts.push(display(body.clone()));
            }
            if let Some(item) = self.post.media.first() {
                parts.push(json!({"type":12,"items":[{"media":{"url":item.image},"description":item.alt}]}));
            }
            if !footer.is_empty() {
                parts.push(display(format!("-# {footer}")));
            }
            let payload = container(parts, self.accent);
            if payload.len() <= MAX_BYTES {
                return Some(payload);
            }
            if self.post.avatar.is_none() && text.is_none() {
                break;
            }
        }
        None
    }
}
