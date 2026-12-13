use super::excerpt;
use linkify::{LinkFinder, LinkKind};
use serde_json::json;

pub(super) struct Caption<'a> {
    raw: &'a str,
    pub full: String,
    prose: String,
    links: Vec<String>,
}

impl<'a> Caption<'a> {
    pub fn new(raw: &'a str) -> Self {
        let raw = raw.trim();
        let mut full = String::new();
        let mut prose = String::new();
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
                full.push_str(&format!("<{url}>"));
                if links.len() < 100 && !links.contains(&url) {
                    links.push(url);
                }
            } else {
                full.push_str(&markdown(s));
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

    pub fn open_graph(&self, budget: usize, truncated: bool) -> String {
        if !truncated && self.raw.len() <= budget && self.raw.lines().count() <= 18 {
            return self.raw.into();
        }
        let mut tail = String::new();
        let mut lines = 18;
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

    pub fn fit(&self, budget: usize, original: &str) -> Option<String> {
        let mut tail = format!("… [Read full post]({original})");
        let mut room = budget.checked_sub(encoded_len(&tail))?;
        for url in &self.links {
            let line = format!("\n<{url}>");
            if let Some(left) = room.checked_sub(encoded_len(&line)) {
                room = left;
                tail.push_str(&line);
            }
        }
        let mut bytes = room;
        loop {
            let excerpt = excerpt(&self.prose, bytes, usize::MAX);
            let mut body = markdown(excerpt.trim_end_matches('…'));
            let size = encoded_len(&body);
            if size <= room {
                body.push_str(&tail);
                return Some(body);
            }
            bytes = bytes * room / size;
        }
    }
}

pub(super) fn encoded_len(text: &str) -> usize {
    json!(text).to_string().replace('<', "\\u003c").len() - 2
}

pub(super) fn markdown(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if "\\*_~`|[]<>#".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
