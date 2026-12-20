use super::{
    Crawler, Link, Media, Metadata, Preview,
    caption::{Captions, markdown},
    date,
    discord::{MAX_BYTES, container, display},
    document, excerpt,
};
use crate::{
    link::GitHub,
    providers::github::{Details, Metric, Repository, State},
};
use serde_json::{Value, json};
use std::fmt::Write;

use super::canvas;
mod code;
mod highlight;
mod image;
use code::Snippet;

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

fn pull_url(url: &str) -> &str {
    url.strip_suffix("/commits")
        .or_else(|| url.strip_suffix("/checks"))
        .unwrap_or(url)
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
        .filter(|_| post.media.is_empty())
        .filter(|_| image::available(kind, post, details, &snippet))
        .and_then(|origin| {
            card_url(
                super::Layout::for_crawler(crawler),
                origin,
                link,
                post,
                details,
            )
        })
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
    let component = crawler
        .discord()
        .then(|| {
            if let Some(repo) = details.repository.as_deref() {
                let base = link.original.split('#').next().unwrap();
                return card.repository(base, repo, image.as_ref());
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
    fn repo_links(&self) -> Vec<String> {
        let repo = &self.details.repo;
        if repo.is_empty() || self.kind == GitHub::Repository {
            vec![]
        } else {
            vec![format!("[{repo}](https://github.com/{repo})")]
        }
    }

    fn link_title(&self) -> bool {
        matches!(
            self.kind,
            GitHub::File | GitHub::Directory | GitHub::Gist | GitHub::Repository | GitHub::Profile
        ) && label(&self.post.title)
    }

    fn link_context(&self) -> bool {
        self.context
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " .#-_/·".contains(c))
    }

    fn heading(&self, header: String, show_avatar: bool) -> Value {
        let heading = display(header);
        if show_avatar && let Some(url) = &self.post.avatar {
            json!({"type":9,"components":[heading],"accessory":{"type":11,"media":{"url":url}}})
        } else {
            heading
        }
    }

    fn header(&self, url: &str) -> String {
        let title = &self.post.title;
        let mut top = self.repo_links();
        let heading = if self.link_title() {
            if !self.context.is_empty() && self.kind != GitHub::Repository {
                top.push(markdown(self.context));
            }
            format!("[{title}]({url})")
        } else {
            if !self.context.is_empty() && self.link_context() {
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

    fn artwork_stats(url: &str, repo: &Repository, compact: bool) -> String {
        let mut stats = Vec::new();
        if let Some(lang) = repo.primary_language() {
            stats.push(format!("{} {}", markdown(&lang.name), lang.percentage()));
        }
        if let Some(license) = &repo.license {
            stats.push(markdown(license));
        }
        for (metric, n) in highlights(repo).filter(|(_, n)| *n > 0) {
            let label = format!("{} {}", count(metric, n), metric.label(n).to_lowercase());
            let path = match metric {
                Metric::Stars => "stargazers",
                Metric::Forks => "forks",
                Metric::Contributors => "graphs/contributors",
                Metric::Authors => {
                    stats.push(format!("{label} (including anonymous)"));
                    continue;
                }
                Metric::Watchers => "watchers",
                Metric::Tags => "tags",
                _ => continue,
            };
            stats.push(if compact {
                label
            } else {
                format!("[{label}]({url}/{path})")
            });
        }
        stats.join(" · ")
    }

    fn repository(&self, url: &str, repo: &Repository, image: Option<&Media>) -> Option<String> {
        let artwork = self.post.media.first();
        let image = artwork.or(image);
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
        let covered =
            artwork.is_none() && image.is_some() && image::cover(self.post, self.details).is_some();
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
                let body = caption.body(compact, 640, url)?;
                if !body.is_empty() {
                    write!(header, "\n{body}").unwrap();
                }
                parts.push(self.heading(header, artwork.is_none() && !compact && !body.is_empty()));
            }
            if let Some(art) = artwork {
                let alt = if compact { title } else { &art.alt };
                parts.push(
                    json!({"type":12,"items":[{"media":{"url":art.image},"description":alt}]}),
                );
                let stats = Self::artwork_stats(url, repo, compact);
                if !stats.is_empty() {
                    parts.push(display(format!("-# {stats}")));
                }
            } else if let Some(image) = image {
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
            let mut actions = links.as_slice();
            if repo.readme
                && !compact
                && !repo.readme_sections.is_empty()
                && let Some((readme, rest)) = links.split_first()
            {
                let mut sections = vec![readme.clone()];
                sections.extend(
                    repo.readme_sections
                        .iter()
                        .map(|(label, anchor)| format!("[{label}]({url}#{anchor})")),
                );
                parts.push(display(sections.join(" · ")));
                actions = rest;
            }
            if !actions.is_empty() {
                parts.push(display(actions.join(" · ")));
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
        let mut links = self.repo_links();
        let title = &self.post.title;
        let target = match self.kind {
            _ if self.link_title() => title,
            GitHub::File | GitHub::Directory | GitHub::Profile => "GitHub",
            _ if self.link_context() => self.context,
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
                parts.push(display(text.body(compact, 660, url)?));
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
            markdown(code)
        } else if !code.is_empty() {
            format!("```{}\n{code}\n```", self.snippet.syntax)
        } else {
            String::new()
        };
        for compact in [false, true] {
            let mut parts = vec![self.heading(header.clone(), !compact)];
            if let Some(text) = &text {
                parts.push(display(text.body(compact, 500, url)?));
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
        .map(|code| Snippet::new(code, &post.title, link.lines, budget))
        .unwrap_or_default()
}

pub(crate) fn cover_owner(post: &Preview) -> Option<u64> {
    let id = crate::providers::github::avatar_id(post.avatar.as_deref()?)?;
    let details = post.github.as_deref()?;
    details.repository.as_ref()?;
    image::cover(post, details).map(|_| id)
}

pub(super) use image::draw;

fn card_url(
    layout: super::Layout,
    origin: &str,
    link: &Link,
    post: &Preview,
    details: &Details,
) -> Option<String> {
    let mut url = layout.key(origin, link);
    if let Some(stats) = details.repository.as_deref() {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        super::REPOSITORY_CARDS.hash(&mut hash);
        post.title.hash(&mut hash);
        post.text.hash(&mut hash);
        details.context.hash(&mut hash);
        stats.avatar_ids.hash(&mut hash);
        post.avatar.hash(&mut hash);
        stats.license.hash(&mut hash);
        stats.branch.hash(&mut hash);
        for total in highlights(stats) {
            total.hash(&mut hash);
        }
        stats.primary_color.hash(&mut hash);
        stats.languages.hash(&mut hash);
        write!(url, "?r={:016x}", hash.finish()).unwrap();
    }
    (url.len() <= 2048 && !url.contains('#')).then_some(url)
}
