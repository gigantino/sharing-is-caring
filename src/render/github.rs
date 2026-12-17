use super::{
    Crawler, Link, Media, Metadata, Preview,
    caption::{Captions, markdown},
    discord::{MAX_BYTES, container, display},
    document, excerpt,
};
use crate::{
    link::{GitHub, Post, github::Lines},
    providers::github::{Details, Metric, Repository, State},
};
use serde_json::json;
use std::fmt::Write;

mod canvas;
mod code;
mod highlight;
mod image;
use code::Snippet;

// Activity counts live on the links below the image. Keep the image to
// one row of project totals, even when GitHub supplies extra counters.
fn highlights(stats: &Repository) -> impl Iterator<Item = (Metric, u64)> {
    stats
        .metrics()
        .filter(|(key, _)| !matches!(key, Metric::Commits | Metric::Issues | Metric::Pulls))
        .take(3)
}

fn count(metric: Metric, n: u64) -> String {
    if metric.capped(n) {
        "5K+".into()
    } else if n < 10_000 {
        super::exact(n)
    } else {
        super::compact(n)
    }
}

fn date(ts: i64) -> Option<String> {
    use chrono::Datelike;
    let time = chrono::DateTime::from_timestamp(ts, 0)?;
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    Some(format!(
        "{} {} {}",
        time.day(),
        months[time.month0() as usize],
        time.year()
    ))
}

fn pull_url(url: &str) -> &str {
    url.strip_suffix("/commits")
        .or_else(|| url.strip_suffix("/checks"))
        .unwrap_or(url)
}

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
    origin: Option<&str>,
    crawler: Crawler,
) -> String {
    let state = details.state.as_ref().map_or("", State::label);
    let accent = image::theme(kind, details, &post.title);
    let snippet = snippet(link, post, details);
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
    let changes = details.changes.map(|[a, d]| format!("+{a} −{d}"));
    facts.extend(changes.as_deref());
    facts.extend(details.facts.iter().map(String::as_str));
    let repo_facts = details
        .repository
        .as_deref()
        .map(Repository::facts)
        .unwrap_or_default();
    facts.extend(repo_facts.iter().map(String::as_str));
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
    let site = site.join(" · ");
    if matches!(kind, GitHub::File | GitHub::Gist) && !snippet.location.is_empty() {
        write!(title, " · {}", snippet.location).unwrap();
    }
    let mut description = post.text.clone();
    if let Some([base, head]) = &details.branches {
        description = format!("{base} ← {head}\n{description}");
    }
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
    let image = origin
        .filter(|_| image::available(kind, post, details, &snippet))
        .and_then(|origin| card_url(origin, link, post, details))
        .map(|url| Media {
            image: url,
            video: None,
            dimensions: None,
            alt: {
                let mut alt = format!("{site} · {title}");
                if details.code.is_none()
                    && let Some(day) = post.published.and_then(date)
                {
                    write!(alt, " · {day}").unwrap();
                }
                write!(alt, "\n{description}").unwrap();
                excerpt(&alt, 1000, 20)
            },
        });
    let component = (crawler == Crawler::Discord)
        .then(|| {
            if let Some(repo) = details.repository.as_deref() {
                return card.repository(&link.original, repo, image.as_ref());
            }
            image
                .as_ref()
                .and_then(|item| card.gallery(link, item))
                .or_else(|| card.component(&link.original))
        })
        .flatten();
    document(
        link,
        crawler,
        None,
        Metadata {
            site: &site,
            title: &excerpt(&title, if crawler == Crawler::Slack { 180 } else { 100 }, 1),
            description: &excerpt(
                &description,
                if crawler == Crawler::Slack { 900 } else { 500 },
                18,
            ),
            accent,
            player_title: None,
            player_size: None,
            media: image.as_ref().map_or(&post.media[..], std::slice::from_ref),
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
            if !self.context.is_empty() && self.kind != GitHub::Repository {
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
        if let Some(day) = self.post.published.and_then(date) {
            byline.push(day);
        }
        if !byline.is_empty() {
            write!(header, "\n-# {}", byline.join(" · ")).unwrap();
        }
        header
    }

    fn repository(&self, url: &str, repo: &Repository, image: Option<&Media>) -> Option<String> {
        let mut links = Vec::new();
        if repo.readme {
            links.push(format!("[README]({url}#readme)"));
        }
        if let Some(n) = repo.releases.filter(|n| *n > 0) {
            let label = if image.is_some() {
                format!("{n} release{}", if n == 1 { "" } else { "s" })
            } else {
                "Releases".into()
            };
            links.push(format!("[{label}]({url}/releases)"));
        }
        for (metric, total, available, path, label) in [
            (
                Metric::Commits,
                repo.commits,
                repo.has_commits,
                "commits",
                "commits",
            ),
            (
                Metric::Issues,
                repo.issues,
                repo.has_issues,
                "issues",
                "issues",
            ),
            (Metric::Pulls, repo.pulls, repo.has_pulls, "pulls", "PRs"),
        ] {
            let text = match total {
                Some(0) if matches!(metric, Metric::Commits) => continue,
                Some(n) if image.is_some() => {
                    let label = if n == 1 {
                        label.trim_end_matches('s')
                    } else {
                        label
                    };
                    format!("{} {label}", count(metric, n))
                }
                None if !available => continue,
                _ => metric.label(0).to_owned(),
            };
            links.push(format!("[{text}]({url}/{path})"));
        }
        let title = &self.post.title;
        let covered = image.is_some() && image::cover(self.post, self.details).is_some();
        if covered && links.is_empty() {
            links.push(format!("[{title}]({url})"));
        }
        let caption = (!covered).then(|| Captions::new(self.post, &[]));
        for compact in [false, true] {
            let mut parts = Vec::new();
            if let Some(caption) = &caption {
                let mut header = self.header(url);
                if self.context != "GitHub" {
                    write!(header, " · {}", markdown(self.context)).unwrap();
                }
                let body = if compact {
                    caption.fit(640, url)?
                } else {
                    caption.full().into_owned()
                };
                if !body.is_empty() {
                    write!(header, "\n{body}").unwrap();
                }
                let heading = display(header);
                parts.push(if !compact && !body.is_empty() && let Some(url) = &self.post.avatar {
                    json!({"type":9,"components":[heading],"accessory":{"type":11,"media":{"url":url}}})
                } else {
                    heading
                });
            }
            if let Some(image) = image {
                let mut alt = format!("{title} · {}", self.footer);
                if covered && !self.post.text.is_empty() {
                    write!(alt, "\n{}", self.post.text).unwrap();
                }
                let alt = excerpt(&alt, if compact { 480 } else { 900 }, 4);
                parts.push(
                    json!({"type":12,"items":[{"media":{"url":image.image},"description":alt}]}),
                );
            } else if !self.footer.is_empty() {
                parts.push(display(markdown(self.footer)));
            }
            if !links.is_empty() {
                parts.push(display(links.join(" · ")));
            }
            let payload = container(parts, self.accent);
            if payload.len() <= MAX_BYTES {
                return Some(payload);
            }
        }
        self.component(url)
    }

    fn shortcuts(&self, url: &str) -> Vec<String> {
        match self.kind {
            GitHub::File if self.details.code.is_some() => {
                let repo = &self.details.repo;
                let base = format!("https://github.com/{repo}");
                let Some(path) = url.strip_prefix(&format!("{base}/blob/")) else {
                    return Vec::new();
                };
                // Blame understands line anchors. History is always for the
                // whole file and Raw doesn't need GitHub's ?plain=1 flag.
                let file = path.split(['?', '#']).next().unwrap();
                let anchor = path.find('#').map_or("", |i| &path[i..]);
                vec![
                    format!("[Raw](https://raw.githubusercontent.com/{repo}/{file})"),
                    format!("[Blame]({base}/blame/{file}{anchor})"),
                    format!("[History]({base}/commits/{file})"),
                ]
            }
            GitHub::Pull if !url.contains('#') => {
                let base = pull_url(url);
                vec![
                    format!("[Diff]({base}/files)"),
                    format!("[Commits]({base}/commits)"),
                ]
            }
            _ => Vec::new(),
        }
    }

    fn gallery(&self, link: &Link, image: &Media) -> Option<String> {
        let url = &link.original;
        let repo = &self.details.repo;
        let mut links = vec![];
        if !repo.is_empty() && self.kind != GitHub::Repository {
            links.push(format!("[{repo}](https://github.com/{repo})"));
        }
        let title = &self.post.title;
        let target = match self.kind {
            GitHub::File
            | GitHub::Gist
            | GitHub::Directory
            | GitHub::Repository
            | GitHub::Profile
                if label(title) =>
            {
                title
            }
            GitHub::File | GitHub::Directory | GitHub::Profile => "GitHub",
            _ if self
                .context
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " .#-_/·".contains(c)) =>
            {
                self.context
            }
            _ => "GitHub",
        };
        links.push(format!("[{target}]({url})"));
        let shortcuts = self.shortcuts(url);
        let mut byline = vec![];
        if self.details.code.is_some()
            && let Some(user) = &self.post.handle
        {
            byline.push(markdown(user));
        }
        // Summary images already include the publication date by the author.
        if (self.details.code.is_some() || self.post.handle.is_none())
            && let Some(day) = self.post.published.and_then(date)
        {
            byline.push(day);
        }
        let caption = (!self.post.text.is_empty()
            && !matches!(self.kind, GitHub::Repository | GitHub::Profile))
        .then(|| Captions::new(self.post, &[]));
        for compact in [false, true] {
            let alt = if compact {
                excerpt(&image.alt, 260, 5)
            } else {
                image.alt.clone()
            };
            let mut parts =
                vec![json!({"type":12,"items":[{"media":{"url":image.image},"description":alt}]})];
            if matches!(self.kind, GitHub::Commit | GitHub::Compare) && self.details.code.is_some()
            {
                parts.push(display(format!("**{}**", markdown(title))));
            }
            if let Some(text) = &caption {
                let content = if compact {
                    text.fit(660, url)?
                } else {
                    text.full().into_owned()
                };
                parts.push(display(content));
            }
            let actions = if compact {
                &shortcuts[..shortcuts.len().min(1)]
            } else {
                &shortcuts
            };
            let footer = links
                .iter()
                .chain(actions)
                .chain(&byline)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" · ");
            parts.push(display(footer));
            let json = container(parts, self.accent);
            if json.len() <= MAX_BYTES {
                return Some(json);
            }
        }
        None
    }

    fn component(&self, url: &str) -> Option<String> {
        let header = self.header(url);
        let footer = markdown(self.footer);
        let shortcuts = self.shortcuts(url);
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
            let mut line = footer.clone();
            if !compact {
                for action in &shortcuts {
                    if !line.is_empty() {
                        line.push_str(" · ");
                    }
                    line.push_str(action);
                }
            }
            if !line.is_empty() {
                parts.push(display(format!("-# {line}")));
            }
            let payload = container(parts, self.accent);
            if payload.len() <= MAX_BYTES {
                return Some(payload);
            }
            if self.post.avatar.is_none() && text.is_none() && shortcuts.is_empty() {
                break;
            }
        }
        None
    }
}

fn snippet(link: &Link, post: &Preview, details: &Details) -> Snippet {
    let budget = 2200usize
        .saturating_sub(link.original.len())
        .clamp(320, 1500);
    details
        .code
        .as_ref()
        .map(|code| Snippet::new(code, &post.title, selection(&link.original), budget))
        .unwrap_or_default()
}

pub use image::draw;

// Discord caches images separately from the page. Bump this when the layout
// changes so even an existing share link can advertise the new artwork.
const CARD_ROOT: &str = "/card/v3";

pub fn card_link(path: &str) -> Option<Link> {
    let path = path.strip_prefix(CARD_ROOT)?;
    let (base, query) = path.split_at(path.find('?').unwrap_or(path.len()));
    let version = query.strip_prefix("?r=");
    let query = if let Some(tag) = version {
        if tag.len() != 16 || !tag.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        ""
    } else {
        query
    };
    let canonical = format!("{}{query}", base.strip_suffix(".png")?);
    let link = Link::parse(&canonical)?;
    (matches!(link.post, Post::GitHub(..))
        && (version.is_none() || matches!(link.post, Post::GitHub(GitHub::Repository, _)))
        && link.share_path == canonical
        && !canonical.contains('#'))
    .then_some(link)
}

fn card_url(origin: &str, link: &Link, post: &Preview, details: &Details) -> Option<String> {
    let path = &link.share_path;
    let (base, query) = path.split_at(path.find('?').unwrap_or(path.len()));
    let mut url = format!("{origin}{CARD_ROOT}{base}.png{query}");
    if let Some(stats) = details.repository.as_deref() {
        // Discord caches the PNG separately. Activity links can change
        // without invalidating the artwork.
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        super::REPOSITORY_CARDS.hash(&mut hash);
        post.title.hash(&mut hash);
        post.text.hash(&mut hash);
        details.context.hash(&mut hash);
        stats.avatar_ids.hash(&mut hash);
        for total in highlights(stats) {
            total.hash(&mut hash);
        }
        stats.languages.hash(&mut hash);
        write!(url, "?r={:016x}", hash.finish()).unwrap();
    }
    (url.len() <= 2048 && !url.contains('#')).then_some(url)
}
