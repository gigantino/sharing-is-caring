use super::{Language, Preview, excerpt};
use linkify::{LinkFinder, LinkKind};
use std::borrow::Cow;

const SOURCE_BYTES: usize = 2000;
const SOURCE_LINES: usize = 64;

fn needs_excerpt(text: &str) -> bool {
    text.len() > SOURCE_BYTES || text.lines().count() > SOURCE_LINES
}

pub(crate) fn translation_source(text: &str) -> String {
    let text = text.trim();
    if needs_excerpt(text) {
        Caption::new(text).excerpt_with_links(SOURCE_BYTES, SOURCE_LINES)
    } else {
        text.to_owned()
    }
}

pub(super) struct Captions<'a> {
    entries: Vec<(String, Caption<'a>)>,
    pub truncated: bool,
}

impl<'a> Captions<'a> {
    pub fn new(preview: &'a Preview, versions: &[(Language, &'a str)]) -> Self {
        let entries = if versions.is_empty()
            || matches!(versions, [(_, text)] if *text == preview.text.trim())
        {
            vec![(String::new(), Caption::new(&preview.text))]
        } else {
            versions
                .iter()
                .map(|(lang, text)| {
                    let kind = if *text == preview.text.trim() {
                        "Original"
                    } else {
                        "Translated"
                    };
                    (format!("{kind} · {}", lang.name), Caption::new(text))
                })
                .collect()
        };
        let truncated =
            preview.truncated || (!versions.is_empty() && needs_excerpt(preview.text.trim()));
        Self { entries, truncated }
    }

    pub fn body(&self, compact: bool, budget: usize, url: &str) -> Option<String> {
        if compact {
            self.fit(budget, url)
        } else {
            Some(self.full().into_owned())
        }
    }

    pub fn full(&self) -> Cow<'_, str> {
        if self.entries[0].0.is_empty() {
            return Cow::Borrowed(&self.entries[0].1.full);
        }
        Cow::Owned(
            self.entries
                .iter()
                .map(|(label, caption)| format!("-# {label}\n{}", caption.full))
                .collect::<Vec<_>>()
                .join("\n\n"),
        )
    }

    pub fn open_graph(&self, budget: usize) -> String {
        let share = budget.saturating_sub(2 * (self.entries.len() - 1)) / self.entries.len();
        self.entries
            .iter()
            .map(|(label, caption)| {
                let mut section = if label.is_empty() {
                    String::new()
                } else {
                    format!("{label}\n")
                };
                let room = share.saturating_sub(section.len());
                let lines = if self.entries.len() > 1 { 7 } else { 18 };
                if !self.truncated
                    && caption.raw.len() <= room
                    && caption.raw.lines().count() <= lines
                {
                    section.push_str(caption.raw);
                } else {
                    section.push_str(&caption.excerpt_with_links(room, lines));
                }
                section
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub fn fit(&self, budget: usize, original: &str) -> Option<String> {
        let share = budget.checked_sub(4 * (self.entries.len() - 1))? / self.entries.len();
        let mut sections = Vec::new();
        let mut linked = false;
        for (label, caption) in &self.entries {
            let mut section = if label.is_empty() {
                String::new()
            } else {
                format!("-# {label}\n")
            };
            let room = share.checked_sub(json_content_len(&section))?;
            if !self.truncated && json_content_len(&caption.full) <= room {
                section.push_str(&caption.full);
            } else {
                section.push_str(&caption.fit(room, (!linked).then_some(original))?);
                linked = true;
            }
            sections.push(section);
        }
        Some(sections.join("\n\n"))
    }
}

struct Caption<'a> {
    raw: &'a str,
    pub full: String,
    prose: String,
    links: Vec<String>,
}

impl<'a> Caption<'a> {
    pub fn new(raw: &'a str) -> Self {
        let raw = raw.trim();
        let mut full = String::with_capacity(raw.len());
        let mut prose = String::with_capacity(raw.len());
        let mut links = Vec::new();
        let mut finder = LinkFinder::new();
        finder.kinds(&[LinkKind::Url]).url_must_have_scheme(false);
        for span in finder.spans(raw) {
            let s = span.as_str();
            let url = match span.kind() {
                Some(_) if s.starts_with("https://") || s.starts_with("http://") => {
                    Some(s.to_owned())
                }
                Some(_) if s.starts_with("www.") || (!s.contains(':') && s.contains('/')) => {
                    Some(format!("https://{s}"))
                }
                _ => None,
            };
            if let Some(url) = url {
                // Markdown escaping in a URL would break underscores, fragments and query strings.
                full.push('<');
                full.push_str(&url);
                full.push('>');
                if links.len() < 100 && !links.contains(&url) {
                    links.push(url);
                }
            } else {
                append_markdown(&mut full, s);
                prose.push_str(s);
            }
        }
        Self {
            raw,
            full,
            prose,
            links,
        }
    }

    fn excerpt_with_links(&self, budget: usize, mut lines: usize) -> String {
        let mut tail = String::new();
        for url in &self.links {
            if lines > 1 && tail.len() + 1 + url.len() + 80 <= budget {
                tail.push('\n');
                tail.push_str(url);
                lines -= 1;
            }
        }
        let text = excerpt(
            &self.prose,
            budget.saturating_sub(tail.len() + '…'.len_utf8()),
            lines,
        );
        format!("{}…{tail}", text.trim_end_matches('…'))
    }

    fn fit(&self, budget: usize, original: Option<&str>) -> Option<String> {
        let mut tail =
            original.map_or_else(|| "…".into(), |url| format!("… [Read full post]({url})"));
        let mut room = budget.checked_sub(json_content_len(&tail))?;
        for url in &self.links {
            let line = format!("\n<{url}>");
            if let Some(left) = room.checked_sub(json_content_len(&line)) {
                room = left;
                tail.push_str(&line);
            }
        }
        let mut bytes = room;
        loop {
            let excerpt = excerpt(&self.prose, bytes, usize::MAX);
            let mut body = markdown(excerpt.trim_end_matches('…'));
            let size = json_content_len(&body);
            if size <= room {
                body.push_str(&tail);
                return Some(body);
            }
            bytes = bytes * room / size;
        }
    }
}

pub(super) fn json_content_len(text: &str) -> usize {
    text.bytes()
        .map(|b| match b {
            b'"' | b'\\' | b'\n' | b'\r' | b'\t' | 8 | 12 => 2,
            b'<' | 0..=31 => 6,
            _ => 1,
        })
        .sum()
}

#[test]
fn byte_budget_matches_the_serialized_script() {
    let text: String = (0..=127u8)
        .map(char::from)
        .chain("日本語🗜️𓅓</script>".chars())
        .collect();
    let encoded = serde_json::to_string(&text)
        .unwrap()
        .replace('<', "\\u003c");
    assert_eq!(json_content_len(&text), encoded.len() - 2);
}

pub(super) fn markdown(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    append_markdown(&mut out, raw);
    out
}

fn append_markdown(out: &mut String, raw: &str) {
    for c in raw.chars() {
        if "\\*_~`|[]<>#".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
}
