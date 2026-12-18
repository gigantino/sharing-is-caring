use super::{Client, Preview, http::get_for};
use crate::link::{Language, Link, Post};
use linkify::LinkFinder;
use serde_json::Value;
use std::fmt::Write;
use url::Url;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Request {
    text: String,
    targets: Vec<Language>,
}

// Only translations go in the cache. /es/, /en,es/ and /es,en/ can reuse
// the same Spanish result when the post is already in English.
pub type Translations = Vec<Option<String>>;

fn is_original(preview: &Preview, lang: Language) -> bool {
    preview.language.as_deref() == Some(lang.code)
}

pub(crate) fn versions<'a>(
    link: &Link,
    preview: &'a Preview,
    translations: &'a [Option<String>],
) -> Vec<(Language, &'a str)> {
    if !translations.iter().any(Option::is_some) {
        return vec![];
    }
    let mut translated = translations.iter();
    link.languages
        .iter()
        .filter_map(|&lang| {
            let text = if is_original(preview, lang) {
                preview.text.trim()
            } else {
                translated.next()?.as_deref()?
            };
            Some((lang, text))
        })
        .collect()
}

impl Request {
    pub fn new(link: &Link, preview: &Preview) -> Option<Self> {
        // Repository metadata can contain code, identifiers and technical terms.
        if matches!(link.post, Post::GitHub(..)) || preview.hub.is_some() {
            return None;
        }
        let targets: Vec<_> = link
            .languages
            .iter()
            .copied()
            .filter(|&lang| !is_original(preview, lang))
            .collect();
        if targets.is_empty() {
            return None;
        }
        let source = if matches!(link.post, Post::YouTube(_)) {
            &preview.title
        } else {
            &preview.text
        };
        let text = crate::render::translation_source(source);
        if !text.chars().any(char::is_alphabetic) {
            return None;
        }
        Some(Self { text, targets })
    }

    pub async fn fetch(&self, client: &Client) -> Translations {
        let masked = Masked::new(&self.text);
        futures_util::future::join_all(
            self.targets
                .iter()
                .map(|lang| masked.translate(client, *lang)),
        )
        .await
    }
}

// Send prose only. A changed or missing placeholder invalidates the translation.
struct Masked<'a> {
    text: String,
    protected: Vec<&'a str>,
}

impl<'a> Masked<'a> {
    fn new(raw: &'a str) -> Self {
        let mut masked = Self {
            text: String::new(),
            protected: Vec::new(),
        };
        let mut finder = LinkFinder::new();
        finder.url_must_have_scheme(false);
        for span in finder.spans(raw) {
            let s = span.as_str();
            if span.kind().is_some() {
                masked.protect(s);
                continue;
            }
            let mut chars = s.char_indices().peekable();
            while let Some((i, c)) = chars.next() {
                if matches!(c, '@' | '#') {
                    let mut end = i + 1;
                    while let Some(&(j, next)) = chars.peek() {
                        if !next.is_alphanumeric() && !matches!(next, '_' | '-' | '.') {
                            break;
                        }
                        end = j + next.len_utf8();
                        chars.next();
                    }
                    masked.protect(&s[i..end]);
                } else if c == '[' {
                    masked.protect("[");
                } else {
                    masked.text.push(c);
                }
            }
        }
        masked
    }

    fn protect(&mut self, value: &'a str) {
        write!(self.text, "[{}]", self.protected.len()).unwrap();
        self.protected.push(value);
    }

    fn restore(&self, text: &str) -> Option<String> {
        let mut seen = vec![false; self.protected.len()];
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('[') {
            let (index, tail) = after.split_once(']')?;
            let i: usize = index.parse().ok()?;
            if *seen.get(i)? {
                return None;
            }
            seen[i] = true;
            out.push_str(before);
            out.push_str(self.protected[i]);
            rest = tail;
        }
        out.push_str(rest);
        seen.into_iter().all(|v| v).then_some(out)
    }

    async fn translate(&self, client: &Client, lang: Language) -> Option<String> {
        if !self.text.chars().any(char::is_alphabetic) {
            return None;
        }
        let url = Url::parse_with_params(
            "https://translate.googleapis.com/translate_a/single",
            &[
                ("client", "gtx"),
                ("sl", "auto"),
                ("tl", lang.code),
                ("dt", "t"),
                ("q", self.text.as_str()),
            ],
        )
        .ok()?;
        let body = get_for(client, url, 2500).await.ok()?;
        let data: Value = serde_json::from_str(&body).ok()?;
        if data[2] == lang.code {
            return self.restore(&self.text);
        }
        let mut text = String::new();
        for segment in data[0].as_array()? {
            text.push_str(segment[0].as_str()?);
        }
        let text = text.trim();
        if text.is_empty() || text.len() > 8192 {
            return None;
        }
        self.restore(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_handles_and_tags_survive_reordering_and_literal_brackets() {
        let m = Masked::new("Visit https://example.org/a_b?t=5&b=7 with @ana #hello [1]");
        assert_eq!(m.text, "Visit [0] with [1] [2] [3]1]");
        assert_eq!(
            m.restore("[1] visita [0] [2] [3]1]").unwrap(),
            "@ana visita https://example.org/a_b?t=5&b=7 #hello [1]"
        );
        for s in [
            "no placeholders",
            "[0][1][2][2][3]",
            "[0][1][2][8]",
            "[0][1][2][",
        ] {
            assert!(m.restore(s).is_none());
        }
    }
}
