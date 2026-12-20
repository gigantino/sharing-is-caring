use super::{
    Crawler, Link, Metadata, Preview,
    caption::{json_content_len, markdown},
    discord::{MAX_BYTES, container, display},
    document, excerpt,
};
use crate::{
    link::{Research, doi_path},
    providers::{research::Details, translation::versions},
};
use serde_json::{Value, json};
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn abstract_text(raw: &str, budget: usize) -> String {
    if budget < '…'.len_utf8() {
        return String::new();
    }
    if raw.len() <= budget {
        let full = markdown(raw);
        if json_content_len(&full) <= budget {
            return full;
        }
    }
    let mut room = budget - '…'.len_utf8();
    let mut used = 0;
    for cluster in raw.graphemes(true) {
        let escaped = cluster
            .bytes()
            .filter(|b| b"\\*_~`|[]<>#".contains(b))
            .count();
        let Some(left) = room.checked_sub(json_content_len(cluster) + 2 * escaped) else {
            break;
        };
        room = left;
        used += cluster.len();
    }
    let prefix = &raw[..used];
    let whole = prefix
        .rsplit_once(char::is_whitespace)
        .filter(|(s, _)| s.len() > used * 9 / 10 && !raw[used..].starts_with(char::is_whitespace))
        .map_or(prefix, |(s, _)| s);
    format!("{}…", markdown(whole.trim_end()))
}

fn accent(kind: Research) -> u32 {
    use Research::*;
    match kind {
        Arxiv => 0xc53532,
        AlphaXiv | AlphaXivSlug => 0xd54258,
        PubMed | Pmc => 0x318acc,
        Doi => 0xf6a621,
        BioRxiv => 0xcf4337,
        MedRxiv => 0x258096,
        Archive => 0x929eab,
        OpenReview => 0xaa3e46,
    }
}

fn joined<'a>(items: impl IntoIterator<Item = &'a str>, sep: &str) -> String {
    items
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}

fn destination(url: &str) -> String {
    url.replace('(', "%28").replace(')', "%29")
}

fn resources(kind: Research, id: &str, details: &Details) -> Vec<(String, String)> {
    use Research::*;
    let mut links = vec![];
    match kind {
        Arxiv | AlphaXiv => {
            links.push(("PDF".into(), format!("https://arxiv.org/pdf/{id}")));
            if kind == AlphaXiv {
                links.push(("arXiv".into(), format!("https://arxiv.org/abs/{id}")));
            } else if !id.contains('/') {
                links.push((
                    "alphaXiv".into(),
                    format!("https://www.alphaxiv.org/abs/{id}"),
                ));
            }
        }
        BioRxiv | MedRxiv => {
            let domain = kind.site().to_ascii_lowercase();
            links.push((
                "PDF".into(),
                format!("https://www.{domain}.org/content/{id}.full.pdf"),
            ));
        }
        _ => {}
    }
    links.extend_from_slice(&details.links);
    if kind != Doi
        && let Some(doi) = details.doi.as_deref().and_then(doi_path)
    {
        links.push(("DOI".into(), format!("https://doi.org/{doi}")));
    }
    links
}

struct Paper<'a> {
    kind: Research,
    id: &'a str,
    link: &'a Link,
    preview: &'a Preview,
    details: &'a Details,
    links: Vec<(String, String)>,
    sections: Vec<String>,
}

impl Paper<'_> {
    fn source(&self) -> String {
        match self.kind {
            Research::Arxiv | Research::AlphaXiv => format!("https://arxiv.org/abs/{}", self.id),
            Research::AlphaXivSlug => format!("https://www.alphaxiv.org/abs/{}", self.id),
            Research::OpenReview => format!("https://openreview.net/forum?id={}", self.id),
            Research::BioRxiv | Research::MedRxiv => format!(
                "https://www.{}.org/content/{}",
                self.kind.site().to_ascii_lowercase(),
                self.id
            ),
            Research::Archive => format!("https://archive.org/details/{}", self.id),
            _ => self
                .link
                .original
                .split('#')
                .next()
                .unwrap_or_default()
                .into(),
        }
    }

    fn citation(&self) -> String {
        let d = self.details;
        let authors = d.authors.join(", ");
        let revision = match self.kind {
            Research::Arxiv | Research::AlphaXiv | Research::BioRxiv | Research::MedRxiv => self
                .id
                .rsplit_once('v')
                .and_then(|(_, n)| n.parse::<u32>().ok()),
            _ => None,
        };
        let primary = if let Some(n) = revision {
            format!("Version {n}. {}", self.source())
        } else {
            d.doi
                .as_deref()
                .and_then(doi_path)
                .map(|p| format!("https://doi.org/{p}"))
                .unwrap_or_else(|| self.source())
        };
        let venue = match (d.venue.as_str(), self.kind) {
            ("", Research::AlphaXiv) => "arXiv",
            ("", site) => site.site(),
            (venue, _) => venue,
        };
        let mut line = String::new();
        for field in [authors.as_str(), &self.preview.title, venue, &d.date] {
            if field.is_empty() {
                continue;
            }
            line.push_str(field);
            if !field.ends_with(['.', '!', '?']) {
                line.push('.')
            }
            line.push(' ');
        }
        if d.is_notice() {
            line.push_str(&format!("[{}] ", d.kind));
        }
        line + &primary
    }

    fn metadata(&self, compact: bool) -> [String; 5] {
        let d = self.details;
        let mut count = 0;
        let mut authors = String::new();
        for name in d.authors.iter().take(if compact { 3 } else { 10 }) {
            if count > 0 {
                if authors.len() + name.len() > if compact { 85 } else { 255 } {
                    break;
                }
                authors.push_str(", ");
            }
            authors.push_str(&excerpt(name, 110, 1));
            count += 1;
        }
        if count < d.authors.len() {
            authors.push_str(&format!(" + {} more", d.authors.len() - count));
        }
        let source = self.kind.site();
        let key = match self.kind {
            Research::PubMed => format!("PMID {}", self.id),
            Research::Archive | Research::OpenReview | Research::AlphaXivSlug => String::new(),
            _ => excerpt(self.id, 96, 1),
        };
        let info = joined([source, &key, &d.date, &d.kind], " · ");
        [
            authors,
            info,
            excerpt(&d.venue, if compact { 80 } else { 200 }, 1),
            if compact {
                String::new()
            } else {
                excerpt(&d.topics.join(" · "), 175, 1)
            },
            excerpt(&d.facts.join(" · "), if compact { 110 } else { 300 }, 1),
        ]
    }

    fn fit_sections(&self, budget: usize) -> String {
        let mut room = budget.saturating_sub((self.sections.len() - 1) * json_content_len("\n\n"));
        let mut result = Vec::new();
        for (i, section) in self.sections.iter().enumerate() {
            let text = abstract_text(section, room / (self.sections.len() - i));
            room -= json_content_len(&text);
            result.push(text);
        }
        result.join("\n\n")
    }

    fn component(&self) -> Option<String> {
        let url = destination(&self.link.original);
        let media = self.preview.media.first();
        let video = media.and_then(|m| m.video.as_deref());
        let title = abstract_text(&self.preview.title, 1250);
        let label = if self.kind == Research::Archive {
            "description"
        } else {
            "abstract"
        };
        let body = self.sections.join("\n\n");
        let footer = self
            .links
            .iter()
            .map(|(name, to)| format!("[{name}]({})", destination(to)))
            .collect::<Vec<_>>();
        let mut best = None;
        for compact in [false, true] {
            let mut lines = self.metadata(compact).map(|s| markdown(&s));
            let mut heading = if title.contains('\\') {
                let site = self.kind.site();
                lines[1] = lines[1].replacen(site, &format!("[{site}]({url})"), 1);
                format!("## {title}")
            } else {
                format!("## [{title}]({url})")
            };
            for (i, line) in lines.iter().enumerate() {
                if !line.is_empty() {
                    heading.push_str(if i == 0 { "\n" } else { "\n-# " });
                    heading.push_str(line);
                }
            }
            let mut parts = vec![display(heading)];
            if video.is_some() {
                parts.push(display("**Video overview** · alphaXiv".into()));
            }
            let body_index = parts.len();
            if !body.is_empty() {
                parts.push(display(String::new()));
            }
            if let Some(item) = media {
                let alt = if video.is_some() {
                    "alphaXiv video overview"
                } else {
                    &item.alt
                };
                let item = json!({"media":{"url": video.unwrap_or(&item.image)},"description":excerpt(alt,if compact {65} else {170},1)});
                let gallery = json!({"type":12,"items":[item]});
                if video.is_some() {
                    parts.insert(body_index, gallery);
                } else {
                    parts.push(gallery);
                }
            }
            if !footer.is_empty() {
                parts.push(display(footer.join(" · ")));
            }
            let used = container(parts.clone(), accent(self.kind)).len();
            let Some(room) = MAX_BYTES.checked_sub(used) else {
                continue;
            };
            if body.is_empty() {
                return Some(container(parts, accent(self.kind)));
            }
            let prefix = if label == "abstract" {
                "**Abstract**\n"
            } else {
                ""
            };
            let available = room.saturating_sub(json_content_len(prefix));
            let full = body.len() <= available && json_content_len(&markdown(&body)) <= available;
            let suffix = if full {
                String::new()
            } else {
                format!(" [Full {label}]({})", destination(&self.source()))
            };
            let text = if full {
                markdown(&body)
            } else {
                self.fit_sections(available.saturating_sub(json_content_len(&suffix)))
            };
            if text.is_empty() {
                continue;
            }
            parts[body_index + usize::from(video.is_some())] =
                display(format!("{prefix}{text}{suffix}"));
            let payload = container(parts, accent(self.kind));
            if payload.len() <= MAX_BYTES {
                if full {
                    return Some(payload);
                }
                best = Some(payload);
            }
        }
        best
    }
}

pub(super) fn page(
    link: &Link,
    kind: Research,
    id: &str,
    preview: &Preview,
    details: &Details,
    crawler: Crawler,
    translations: &[Option<String>],
) -> String {
    let mut sections = Vec::new();
    let source = std::cell::LazyCell::new(|| super::translation_source(&preview.text));
    for (language, text) in versions(link, preview, translations) {
        if text != preview.text && text != *source {
            sections.push(format!("{}\n{text}", language.name))
        }
    }
    if sections.is_empty() {
        sections.push(preview.text.clone());
    } else {
        sections.push(format!("Original\n{}", preview.text));
    }
    let paper = Paper {
        kind,
        id,
        link,
        preview,
        details,
        links: resources(kind, id, details),
        sections,
    };
    let fields = paper.metadata(false);
    let description = joined(
        [
            &fields[0],
            &fields[1],
            &fields[2],
            &paper.sections.join("\n\n"),
            &fields[3],
            &fields[4],
        ]
        .map(String::as_str),
        "\n",
    );
    let page = document(
        link,
        crawler,
        None,
        Metadata {
            site: kind.site(),
            title: &preview.title,
            description: &description,
            accent: accent(kind),
            player_title: None,
            player_size: None,
            media: &preview.media,
            avatar: None,
            component: if crawler.discord() {
                paper.component()
            } else {
                None
            },
        },
    );
    if crawler == Crawler::Preview
        && let Ok(mut data) = serde_json::from_str::<Value>(&page)
    {
        data["research"] = json!({
           "title":preview.title,"authors":details.authors,"abstract":preview.text,
           "citation":paper.citation(),"resources":paper.links,"source":link.original,
           "kind":kind.site(),"publication_type":details.kind,"venue":details.venue,"date":details.date,"topics":details.topics,"facts":details.facts
        });
        return data.to_string();
    }
    page
}

#[test]
fn clipping_accounts_for_markdown_json_and_graphemes() {
    for text in [
        "abc<",
        "a_字# *👩‍🔬*.",
        "</script> & \"b\"\n[]",
        "👩‍🔬".repeat(90).as_str(),
    ] {
        let full = markdown(text);
        for budget in 0..=json_content_len(&full) + 1 {
            let body = abstract_text(text, budget);
            assert!(json_content_len(&body) <= budget);
            if budget >= json_content_len(&full) {
                assert_eq!(body, full)
            } else if budget >= 3 {
                assert!(body.ends_with('…'))
            }
        }
    }
}
