use html_escape::decode_html_entities;
use std::borrow::Cow;

pub(super) struct Tag<'a> {
    name: &'a str,
    attrs: Vec<(&'a str, Cow<'a, str>)>,
    text: &'a str,
    self_closing: bool,
    pub parent: Option<usize>,
    end: usize,
}

impl Tag<'_> {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_ref())
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.attr("class")
            .is_some_and(|s| s.split_ascii_whitespace().any(|c| c == class))
    }

    pub fn meta(&self, key: &str) -> Option<&str> {
        if self.attr("property").or_else(|| self.attr("name"))? == key {
            self.attr("content")
        } else {
            None
        }
    }
}

fn word<'a>(input: &mut &'a str, stop: &str) -> Option<&'a str> {
    let end = input.find(|c: char| c.is_ascii_whitespace() || stop.contains(c))?;
    let (value, rest) = input.split_at(end);
    *input = rest;
    Some(value)
}

fn find_tag(input: &str) -> Option<usize> {
    input.match_indices('<').find_map(|(i, _)| {
        let b = *input.as_bytes().get(i + 1)?;
        (b.is_ascii_alphabetic()
            || matches!(b, b'!' | b'?')
            || (b == b'/'
                && input
                    .as_bytes()
                    .get(i + 2)
                    .is_some_and(u8::is_ascii_alphabetic)))
        .then_some(i)
    })
}

fn next_tag<'a>(input: &mut &'a str, keep: fn(&str, &str) -> bool) -> Option<Tag<'a>> {
    let mut rest = &input[find_tag(input)? + 1..];
    let mut attrs = Vec::new();
    let mut self_closing = false;
    let name = if let Some(comment) = rest.strip_prefix("!--") {
        rest = comment.split_once("-->")?.1;
        "!"
    } else if rest.starts_with(['!', '?']) {
        rest = rest.split_once('>')?.1;
        "!"
    } else {
        let raw_name = word(&mut rest, ">")?;
        self_closing = raw_name.ends_with('/');
        let name = raw_name.trim_end_matches('/');
        loop {
            rest = rest.trim_ascii_start();
            if let Some(tail) = rest.strip_prefix('>') {
                rest = tail;
                break;
            }
            if let Some(tail) = rest.strip_prefix("/>") {
                rest = tail;
                self_closing = true;
                break;
            }
            if let Some(tail) = rest.strip_prefix('/').or_else(|| rest.strip_prefix('=')) {
                rest = tail;
                continue;
            }
            let key = word(&mut rest, "=/>")?;
            let value = if let Some(value) = rest.trim_ascii_start().strip_prefix('=') {
                rest = value.trim_ascii_start();
                match rest.as_bytes().first()? {
                    &quote @ (b'"' | b'\'') => {
                        let (value, tail) = rest[1..].split_once(quote as char)?;
                        rest = tail;
                        value
                    }
                    _ => word(&mut rest, ">")?,
                }
            } else {
                ""
            };
            if !name.starts_with('/') && keep(name, key) {
                attrs.push((key, decode_html_entities(value)));
            }
        }
        name
    };
    let end = if !self_closing
        && ["script", "style", "title", "textarea", "noscript", "iframe"]
            .iter()
            .any(|s| name.eq_ignore_ascii_case(s))
    {
        rest.match_indices("</").find_map(|(i, _)| {
            let tail = &rest[i + 2..];
            let (tag, after) = tail.split_at_checked(name.len())?;
            (tag.eq_ignore_ascii_case(name) && after.trim_ascii_start().starts_with('>'))
                .then_some(i)
        })
    } else {
        find_tag(rest)
    };
    let (text, tail) = rest.split_at(end.unwrap_or(rest.len()));
    *input = tail;
    Some(Tag {
        name,
        attrs,
        text,
        self_closing,
        parent: None,
        end: 0,
    })
}

pub(super) fn explainer(mut input: &str) -> Option<String> {
    if !input.contains("<video ") {
        return None;
    }
    while let Some(tag) = next_tag(&mut input, |name, key| {
        name == "video" && matches!(key, "src" | "aria-label")
    }) {
        if tag.name == "video" && tag.attr("aria-label") == Some("Video explainer") {
            return tag.attr("src").map(String::from);
        }
    }
    None
}

pub(super) fn find_href<T>(mut input: &str, find: impl Fn(&str) -> Option<T>) -> Option<T> {
    while let Some(tag) = next_tag(&mut input, |name, key| {
        name.eq_ignore_ascii_case("a") && key.eq_ignore_ascii_case("href")
    }) {
        if let Some(value) = tag.attr("href").and_then(&find) {
            return Some(value);
        }
    }
    None
}

pub(super) fn plain_text(mut input: &str) -> String {
    let mut text = input[..find_tag(input).unwrap_or(input.len())].to_owned();
    while let Some(tag) = next_tag(&mut input, |_, _| false) {
        if !tag.self_closing
            && (tag.name.eq_ignore_ascii_case("script") || tag.name.eq_ignore_ascii_case("style"))
        {
            continue;
        }
        if ["br", "p", "/p", "div", "/div", "li"]
            .iter()
            .any(|name| tag.name.eq_ignore_ascii_case(name))
        {
            text.push(' ');
        }
        text.push_str(tag.text);
    }
    decode_html_entities(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Default)]
pub(super) struct Head<'a> {
    pub meta: Vec<Tag<'a>>,
    pub title: Option<Cow<'a, str>>,
}

pub(super) fn metadata(mut input: &str, head_limit: Option<usize>) -> Head<'_> {
    if let Some(limit) = head_limit {
        input = &input[..input.floor_char_boundary(limit)];
    }
    let mut head = Head::default();
    while let Some(tag) = next_tag(&mut input, |name, _| name.eq_ignore_ascii_case("meta")) {
        if head_limit.is_some() && tag.name.eq_ignore_ascii_case("/head") {
            break;
        }
        if tag.name.eq_ignore_ascii_case("meta") {
            head.meta.push(tag);
        } else if tag.name.eq_ignore_ascii_case("title")
            && !tag.self_closing
            && head.title.is_none()
        {
            head.title = Some(decode_html_entities(tag.text));
        }
    }
    head
}

pub(super) fn div<'a>(mut input: &'a str, id: &str, limit: usize) -> Option<Vec<Tag<'a>>> {
    loop {
        input = &input[find_tag(input)?..];
        let source = input;
        let tag = next_tag(&mut input, |name, key| {
            name.eq_ignore_ascii_case("div") && key.eq_ignore_ascii_case("id")
        })?;
        if tag.name.eq_ignore_ascii_case("div") && tag.attr("id") == Some(id) {
            input = &source[..source.floor_char_boundary(limit)];
            break;
        }
    }
    let mut tags: Vec<Tag> = vec![];
    let mut stack: Vec<usize> = vec![];
    while let Some(mut tag) = next_tag(&mut input, |_, _| true) {
        tag.end = tags.len();
        if let Some(close) = tag.name.strip_prefix('/') {
            if let Some(pos) = stack
                .iter()
                .rposition(|&i| tags[i].name.eq_ignore_ascii_case(close))
            {
                for i in stack.drain(pos..) {
                    tags[i].end = tags.len();
                }
            }
            if stack.is_empty() {
                break;
            }
        } else if tag.name != "!" {
            tag.parent = stack.last().copied();
            if !tag.self_closing
                && ![
                    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
                    "param", "source", "track", "wbr",
                ]
                .iter()
                .any(|s| tag.name.eq_ignore_ascii_case(s))
            {
                stack.push(tags.len());
            }
            if stack.is_empty() && tags.is_empty() {
                tags.push(tag);
                break;
            }
        }
        tags.push(tag);
    }
    for i in stack {
        tags[i].end = tags.len();
    }
    Some(tags)
}

pub(super) fn text<'a>(tags: &'a [Tag], start: usize) -> impl Iterator<Item = Cow<'a, str>> {
    tags[start..tags[start].end].iter().map(|tag| {
        if tag.name.eq_ignore_ascii_case("script") || tag.name.eq_ignore_ascii_case("style") {
            Cow::Borrowed(tag.text)
        } else {
            decode_html_entities(tag.text)
        }
    })
}

#[test]
fn metadata_ignores_markup_in_comments_attributes_and_scripts() {
    let source = r#"<head>
        <!-- <meta property='og:title' content='https://example.org'> -->
        <SCRIPT>let fake = "<meta name='og:title' content='script'>"</SCRIPT>
        <noscript><meta name="description" content="Enable JS"></noscript>
        <iframe><meta name="description" content="Frame"></iframe>
        <svg><title/></svg>
        <TiTle>Rock &amp; Roll &#x2665;</title>
        <META disabled / data-name='og:title' CONTENT = 'a > b &quot;yes&quot;' PrOPerty="og:title">
        <meta name=description content="Don’t &amp; won’t">
        </HEAD><meta property='og:title' content='body'>"#;
    let head = metadata(source, Some(source.len()));
    assert_eq!(head.title.as_deref(), Some("Rock & Roll ♥"));
    assert_eq!(head.meta.len(), 2);
    assert_eq!(metadata(source, None).meta.len(), 3);
    assert_eq!(head.meta[0].meta("og:title"), Some("a > b \"yes\""));
    assert_eq!(head.meta[1].meta("description"), Some("Don’t & won’t"));
}

#[test]
fn incomplete_tags_do_not_leak_partial_values() {
    let input = "<meta name='og:title' content='résumé'>";
    assert!(
        metadata(input, Some(input.find('é').unwrap() + 1))
            .meta
            .is_empty()
    );
    assert!(metadata(input, Some(input.len() - 1)).meta.is_empty());
}

#[test]
fn plain_text_keeps_visible_words_and_decodes_entities() {
    assert_eq!(
        plain_text(
            "  Intro<p>A&nbsp; &amp; <b>B</b><br/>C</p><script>hidden</script><script/>D <3 </3 <style>x</style>E  "
        ),
        "Intro A & B C D <3 </3 E"
    );
}
