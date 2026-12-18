pub mod github;
#[cfg(test)]
mod github_tests;
mod huggingface;
mod shared;
pub use github::{GitHub, Lines};
pub use huggingface::Hub;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
pub use shared::Share;

pub const LINK_LIMIT: usize = 4096;
/// Maximum number of distinct translation targets in one share link.
pub const MAX_LANGUAGES: usize = 2;

#[cfg(feature = "browser")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn shorten(input: &str) -> Option<String> {
    Link::parse(input).map(|link| link.share_path)
}

/// Resolve the same path in a browser service worker and on the server.
#[cfg_attr(feature = "browser", wasm_bindgen::prelude::wasm_bindgen)]
pub fn destination(path: &str, user_agent: &str) -> Option<String> {
    Link::parse(path).map(|link| link.into_destination(user_agent))
}

/// Only fields that change the upstream response belong in the cache key.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Post {
    GitHub(GitHub, String),
    Shared(Share, String),
    X(String),
    Instagram(String),
    YouTube(String),
    Bluesky { actor: String, key: String },
    HuggingFace(Hub, String),
}

impl Post {
    /// Whether a client may offer translation for this kind of preview.
    /// The server still checks the actual content before sending any text.
    pub fn can_translate(&self) -> bool {
        match self {
            Self::GitHub(..) => false,
            Self::HuggingFace(kind, _) => matches!(kind, Hub::Post | Hub::Blog),
            Self::Shared(..)
            | Self::X(_)
            | Self::Instagram(_)
            | Self::YouTube(_)
            | Self::Bluesky { .. } => true,
        }
    }

    pub fn site(&self) -> &'static str {
        match self {
            Self::GitHub(..) => "GitHub",
            Self::HuggingFace(..) => "Hugging Face",
            Self::Shared(share, _) => share.site(),
            Self::X(_) => "X",
            Self::Instagram(_) => "Instagram",
            Self::YouTube(_) => "YouTube",
            Self::Bluesky { .. } => "Bluesky",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
}

impl Language {
    /// Translation targets in picker order, from the same list as the parser.
    pub fn all() -> impl Iterator<Item = Self> {
        include_str!("../../assets/languages.txt")
            .lines()
            .filter_map(|line| {
                let (code, name) = line.split_once(' ')?;
                Some(Self { code, name })
            })
    }

    pub fn parse(code: &str) -> Option<Self> {
        static LANGUAGES: std::sync::LazyLock<Vec<Language>> =
            std::sync::LazyLock::new(|| Language::all().collect());
        LANGUAGES
            .iter()
            .copied()
            .find(|language| language.code.eq_ignore_ascii_case(code))
    }
}

/// The destination of a file link. Only a rendered page supports line selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileKind {
    Page,
    Raw,
    Download,
}

#[derive(Debug)]
pub struct Link {
    pub languages: Vec<Language>,
    pub post: Post,
    pub original: String,
    pub share_path: String,
    /// Like a line selection, this belongs to the link and leaves the post cache key unchanged.
    pub file: Option<FileKind>,
    /// A parsed line range on a file page or a named file in a gist.
    pub lines: Option<Lines>,
    pub media_index: Option<usize>,
    pub start_seconds: Option<u32>,
}

impl Link {
    /// A gist can display an existing selection but needs a filename to edit it.
    pub fn can_select_lines(&self) -> bool {
        self.file == Some(FileKind::Page)
    }

    /// YouTube bounces phone browsers from www to m, and desktops back to www.
    /// Only choose a host for the click. Embeds always use the standard player.
    pub fn into_destination(self, user_agent: &str) -> String {
        if matches!(self.post, Post::YouTube(_))
            && ["Android", "iPhone", "iPad", "iPod"]
                .iter()
                .any(|token| user_agent.contains(token))
        {
            return self
                .original
                .replacen("https://www.youtube.com/", "https://m.youtube.com/", 1);
        }
        self.original
    }

    /// An ID-only post can link directly to the author once the preview arrives.
    pub fn with_x_author(&self, handle: &str) -> Option<Self> {
        let Post::X(id) = &self.post else { return None };
        if self.media_index.is_some() || !self.original.starts_with("https://x.com/i/status/") {
            return None;
        }
        let mut direct = Self::x(&[handle.strip_prefix('@')?, "status", id])?;
        direct.languages.clone_from(&self.languages);
        Some(direct)
    }

    /// Accept a full URL, a domain and path, or a path after replacing the domain.
    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        if input.len() > LINK_LIMIT
            || input
                .bytes()
                .any(|b| matches!(b, b'\\' | b'\r' | b'\n' | b'\t'))
        {
            return None;
        }
        // The language prefix belongs to the share link, never the source URL.
        // Keep /sv/status/20 valid for an X account named "sv".
        if let Some((prefix, path)) = input.strip_prefix('/').and_then(|s| s.split_once('/'))
            && (prefix.len() == 2 || prefix.contains(','))
            && !matches!(prefix, "gh" | "hf")
            && !path.starts_with("status/")
            && !path.starts_with("statuses/")
            && let Some(languages) = targets(prefix)
        {
            let (prefix, source) = input.split_at(1 + prefix.len());
            let mut link = Self::source(source)?;
            // Older clients could attach targets to repository pages. Keep the
            // destination working without minting aliases for untranslated previews.
            if link.post.can_translate() {
                link.share_path.insert_str(0, prefix);
                link.share_path[..prefix.len()].make_ascii_lowercase();
                link.languages = languages;
            }
            return Some(link);
        }
        Self::source(input)
    }

    fn source(input: &str) -> Option<Self> {
        let share = input.starts_with('/');
        let rest = input.strip_prefix('/').unwrap_or(input);
        let (rest, fragment) = rest
            .split_once('#')
            .map_or((rest, None), |(p, f)| (p, Some(f)));
        let (path, params) = rest.split_once('?').unwrap_or((rest, ""));
        // Keep the remaining repository file path in the last slot. Other
        // platforms validate every component and reject embedded slashes.
        let mut parts = [""; 9];
        let mut len = 0;
        for part in path.trim_end_matches('/').splitn(parts.len(), '/') {
            *parts.get_mut(len)? = part;
            len += 1;
        }
        let segments = &parts[..len];
        // Every supported host is an ASCII literal. Match the entire authority,
        // never a suffix, and construct the destination from validated fields.
        match segments {
            [scheme, "", host, tail @ ..] if scheme.eq_ignore_ascii_case("https:") => {
                Self::platform(
                    host.strip_suffix(":443").unwrap_or(host),
                    tail,
                    params,
                    fragment,
                )
            }
            [scheme, "", host, tail @ ..] if scheme.eq_ignore_ascii_case("http:") => {
                Self::platform(
                    host.strip_suffix(":80").unwrap_or(host),
                    tail,
                    params,
                    fragment,
                )
            }
            [host, tail @ ..] if host.contains('.') => Self::platform(
                host.strip_suffix(":443").unwrap_or(host),
                tail,
                params,
                fragment,
            ),
            _ if !share => None,
            ["hf", path @ ..] if !matches!(path, ["status" | "statuses", _]) => {
                huggingface::link(path, params, fragment)
            }
            ["gh", path @ ..] => github::link(path, params, fragment, true),
            ["gist", path @ ..] => github::gist(path, params, fragment),
            ["x", id] => Self::x(&["status", id]),
            ["x", user, id] if !reserved_path(user) => Self::x(&[user, "status", id]),
            ["x", user, id, suffix] => {
                let (kind, n) = suffix.split_at_checked(1)?;
                let kind = match kind {
                    "p" => "photo",
                    "v" => "video",
                    _ => return None,
                };
                Self::x(&[user, "status", id, kind, n])
            }
            ["a", id] if id.len() == 36 => Share::PublishedArtifact.link(id),
            ["a" | "artifact", id] => Share::Artifact.link(id),
            ["public", "artifacts", id] => Share::PublishedArtifact.link(id),
            ["canvas", "shared", id] | ["canvas", id] => Share::Canvas.link(id),
            ["g", id] if id.starts_with("cx_") => Share::Thread.link(id),
            ["s", id] => Share::Thread.link(id),
            ["g", id] => Share::Chat.link(id),
            ["site", id] => Share::Site.link(id),
            ["b", actor, key] => Self::bluesky(&["profile", actor, "post", key]),
            ["r", code] => Self::instagram(&["reel", code], params),
            ["watch"] | ["shorts" | "live" | "embed", _] => {
                Self::youtube("youtube.com", segments, params, fragment)
            }
            [id] if video_id(id) => Self::youtube("youtu.be", segments, params, fragment),
            ["profile", _, "post", _] => Self::bluesky(segments),
            [_, "status" | "statuses", _, ..] | ["i", "web", "status", _] | ["status", _] => {
                Self::x(segments)
            }
            ["p" | "reel" | "reels" | "tv", _] | [_, "p" | "reel" | "reels" | "tv", _] => {
                Self::instagram(segments, params)
            }
            _ => None,
        }
    }

    fn platform(host: &str, path: &[&str], params: &str, fragment: Option<&str>) -> Option<Self> {
        let lower;
        let host = if host.bytes().any(|b| b.is_ascii_uppercase()) {
            lower = host.to_ascii_lowercase();
            lower.as_str()
        } else {
            host
        };
        if let Some(site) = host.strip_suffix(".chatgpt.site") {
            return if path.is_empty() {
                Share::Site.link(site)
            } else {
                None
            };
        }
        let host = host.strip_prefix("www.").unwrap_or(host);
        match host {
            "huggingface.co" | "hf.co" => huggingface::link(path, params, fragment),
            "github.com" => github::link(path, params, fragment, false),
            "raw.githubusercontent.com" => github::raw(path, params, fragment),
            "gist.github.com" => github::gist(path, params, fragment),
            "x.com" | "twitter.com" | "mobile.twitter.com" | "mobile.x.com" | "fixupx.com"
            | "fixvx.com" | "vxtwitter.com" | "fxtwitter.com" => Self::x(path),
            "instagram.com" | "ddinstagram.com" | "uuinstagram.com" => {
                Self::instagram(path, params)
            }
            "youtube.com"
            | "youtu.be"
            | "m.youtube.com"
            | "music.youtube.com"
            | "youtube-nocookie.com" => Self::youtube(host, path, params, fragment),
            "bsky.app" | "fxbsky.app" => Self::bluesky(path),
            "claude.ai" => match path {
                ["artifact", id] => Share::Artifact.link(id),
                ["public", "artifacts", id] => Share::PublishedArtifact.link(id),
                _ => None,
            },
            "chatgpt.com" => match path {
                ["s", id] => Share::Thread.link(id),
                ["share", id] => Share::Chat.link(id),
                ["canvas", "shared", id] => Share::Canvas.link(id),
                _ => None,
            },
            _ => None,
        }
    }

    fn x(path: &[&str]) -> Option<Self> {
        let (user, id, rest) = match path {
            [user, "status" | "statuses", id, tail @ ..] if handle(user, 15, "_") => {
                (*user, *id, tail)
            }
            ["i", "web", "status", id, tail @ ..] | ["status", id, tail @ ..] => ("i", *id, tail),
            _ => return None,
        };
        if id.len() > 20
            || id.starts_with('0')
            || !id.bytes().all(|b| b.is_ascii_digit())
            || id.parse::<u64>().is_err()
        {
            return None;
        }
        let mut original = format!("https://x.com/{user}/status/{id}");
        let share_path;
        let mut media_index = None;
        match rest {
            [] if user == "i" => share_path = format!("/x/{id}"),
            [] if reserved_path(user) => share_path = format!("/x.com/{user}/status/{id}"),
            [] => share_path = format!("/x/{user}/{id}"),
            [kind @ ("photo" | "video"), number] => {
                let n = index(number, 4)?;
                media_index = Some(n - 1);
                // X's ID-only /i/status redirect does not support media suffixes.
                let account = if user == "i" { "i/web" } else { user };
                original = format!("https://x.com/{account}/status/{id}/{kind}/{n}");
                let selector = if *kind == "photo" { "p" } else { "v" };
                share_path = format!("/x/{user}/{id}/{selector}{n}");
            }
            _ => return None,
        };
        Some(Self {
            languages: Vec::new(),
            file: None,
            lines: None,
            post: Post::X(id.into()),
            original,
            share_path,
            media_index,
            start_seconds: None,
        })
    }

    fn instagram(path: &[&str], params: &str) -> Option<Self> {
        let (kind, code) = match path {
            [kind, code] => (*kind, *code),
            [user, kind, code] if handle(user, 30, "._") => (*kind, *code),
            _ => return None,
        };
        let kind = match kind {
            "reels" | "reel" => "reel",
            "p" | "tv" => kind,
            _ => return None,
        };
        if !handle(code, 32, "_-") {
            return None;
        }
        let mut original = format!("https://www.instagram.com/{kind}/{code}/");
        let short_kind = if kind == "reel" { "r" } else { kind };
        let mut share_path = format!("/{short_kind}/{code}");
        let mut media_index = None;
        if let Some(number) = query(params, "img_index").or_else(|| query(params, "i")) {
            let n = index(&number, 20)?;
            media_index = Some(n - 1);
            original.push_str(&format!("?img_index={n}"));
            share_path.push_str(&format!("?i={n}"));
        }
        Some(Self {
            languages: Vec::new(),
            file: None,
            lines: None,
            post: Post::Instagram(code.into()),
            original,
            share_path,
            media_index,
            start_seconds: None,
        })
    }

    fn youtube(host: &str, path: &[&str], params: &str, fragment: Option<&str>) -> Option<Self> {
        let id = match (host, path) {
            ("youtu.be", [id]) => id.to_string(),
            ("youtu.be", _) => return None,
            (_, ["watch"]) => query(params, "v")?,
            (_, ["shorts" | "live" | "embed", id]) => id.to_string(),
            _ => return None,
        };
        if !video_id(&id) {
            return None;
        }
        let mut original = format!("https://www.youtube.com/watch?v={id}");
        let mut share_path = format!("/{id}");
        let start_seconds = query(params, "t")
            .or_else(|| query(params, "start"))
            .or_else(|| fragment?.strip_prefix("t=").map(String::from))
            .and_then(|v| timestamp(&v))
            .filter(|&t| t > 0);
        if let Some(t) = start_seconds {
            original.push_str(&format!("&t={t}s"));
            share_path.push_str(&format!("?t={t}"));
        }
        Some(Self {
            languages: Vec::new(),
            file: None,
            lines: None,
            post: Post::YouTube(id),
            original,
            share_path,
            media_index: None,
            start_seconds,
        })
    }

    fn bluesky(path: &[&str]) -> Option<Self> {
        let ["profile", actor, "post", key] = path else {
            return None;
        };
        let actor = actor.to_ascii_lowercase();
        let valid = actor.strip_prefix("did:plc:").map_or_else(
            || actor.contains('.') && handle(&actor, 253, ".-"),
            |did| handle(did, 24, ""),
        );
        if !valid || !handle(key, 32, "_-") {
            return None;
        }
        let original = format!("https://bsky.app/profile/{actor}/post/{key}");
        let share_path = format!("/b/{actor}/{key}");
        Some(Self {
            languages: Vec::new(),
            file: None,
            lines: None,
            post: Post::Bluesky {
                actor,
                key: key.to_string(),
            },
            original,
            share_path,
            media_index: None,
            start_seconds: None,
        })
    }
}

// /x/status/20 already means the X account "x", and /x/p/20 is an
// Instagram permalink. Keep those existing replaced-domain URLs unambiguous.
fn reserved_path(user: &str) -> bool {
    matches!(user, "status" | "statuses" | "p" | "tv" | "reel" | "reels")
}

fn targets(prefix: &str) -> Option<Vec<Language>> {
    let mut languages = Vec::with_capacity(MAX_LANGUAGES);
    for code in prefix.split(',') {
        let language = Language::parse(code)?;
        if languages.len() == MAX_LANGUAGES || languages.contains(&language) {
            return None;
        }
        languages.push(language);
    }
    Some(languages)
}

fn query(params: &str, key: &str) -> Option<String> {
    form_urlencoded::parse(params.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

fn handle(s: &str, max: usize, extra: &str) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || extra.as_bytes().contains(&c))
}

const PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'@');

// Repository file pickers can encode the separators in a nested filename.
// Validate the decoded path before building either the web or raw URL.
fn repository_path(raw: &str) -> Option<String> {
    let decoded = percent_decode_str(raw).decode_utf8().ok()?;
    if decoded.contains('\\')
        || decoded.contains(char::is_control)
        || decoded.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return None;
    }
    let encoded = utf8_percent_encode(&decoded, PATH).to_string();
    (encoded.len() <= 1500).then_some(encoded)
}

fn video_id(id: &str) -> bool {
    id.len() == 11 && handle(id, 11, "-_")
}

fn index(s: &str, max: usize) -> Option<usize> {
    s.parse().ok().filter(|n| (1..=max).contains(n))
}

fn timestamp(s: &str) -> Option<u32> {
    let mut remaining = s;
    let mut total = 0u32;
    for (unit, multiplier) in [('h', 3600), ('m', 60), ('s', 1)] {
        if let Some((digits, rest)) = remaining.split_once(unit) {
            total = total.checked_add(digits.parse::<u32>().ok()?.checked_mul(multiplier)?)?;
            remaining = rest;
            if unit == 's' && !remaining.is_empty() {
                return None;
            }
        }
    }
    if remaining.is_empty() {
        Some(total)
    } else {
        total.checked_add(remaining.parse().ok()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_language_picker_lists_every_accepted_target_once() {
        let options: Vec<_> = Language::all().collect();
        assert_eq!(
            options.len(),
            include_str!("../../assets/languages.txt").lines().count()
        );
        assert!(!options.is_empty());
        for (i, language) in options.iter().enumerate() {
            assert!(!language.name.is_empty());
            assert!(!options[..i].iter().any(|other| other.code == language.code));
            let path = format!("/{}/x/jack/20", language.code.to_ascii_uppercase());
            assert_eq!(Link::parse(&path).unwrap().languages, [*language]);
        }
    }

    #[test]
    fn repository_links_accept_old_language_prefixes_without_copying_them() {
        for path in [
            "/gh/o/r",
            "/gh/o/r/b/main/a.rs?L2-L4",
            "/hf/org/r",
            "/hf/datasets/org/data",
        ] {
            let plain = Link::parse(path).unwrap();
            let prefixed = Link::parse(&format!("/sv,de{path}")).unwrap();
            assert!(prefixed.languages.is_empty(), "{path}");
            assert_eq!(prefixed.share_path, plain.share_path);
            assert_eq!(prefixed.original, plain.original);
            assert_eq!(prefixed.post, plain.post);
        }
        let blog = Link::parse("/sv/hf/blog/smolagents").unwrap();
        assert_eq!(blog.languages, [Language::parse("sv").unwrap()]);
        assert_eq!(blog.share_path, "/sv/hf/blog/smolagents");
    }

    #[test]
    fn preview_controls_follow_the_parsed_destination() {
        use FileKind::*;
        for (input, file, translate) in [
            ("github.com/o/r/blob/main/a.rs#L2-L4", Some(Page), false),
            ("raw.githubusercontent.com/o/r/main/a.rs", Some(Page), false),
            ("github.com/o/r/pull/42/files", None, false),
            ("github.com/o/r/tree/main/blob", None, false),
            ("hf.co/org/blob", None, false),
            ("hf.co/org/r/blob/main/a.rs#L2", Some(Page), false),
            ("hf.co/datasets/org/r/raw/main/model.txt", Some(Raw), false),
            (
                "hf.co/spaces/org/r/resolve/dev/app.py?download=true",
                Some(Download),
                false,
            ),
            ("hf.co/org/r/tree/main/blob/dir", None, false),
            ("hf.co/blog/smolagents", None, true),
            ("hf.co/posts/jane/23", None, true),
            ("/de,es/x/jack/20", None, true),
            ("youtu.be/jNQXAC9IVRw", None, true),
        ] {
            let parsed = Link::parse(input).unwrap_or_else(|| panic!("{input}"));
            let shared = Link::parse(&parsed.share_path).unwrap();
            for link in [parsed, shared] {
                assert_eq!(link.file, file, "{input}");
                assert_eq!(link.post.can_translate(), translate, "{input}");
            }
        }
    }

    #[test]
    fn clients_can_read_lines_and_limits_without_reparsing_the_destination() {
        let selection = Some(Lines { first: 3, last: 8 });
        for url in [
            "github.com/o/r/blob/main/a.rs#L3C5-L8C2",
            "hf.co/o/r/blob/main/a.rs#L3-L8",
            "gist.github.com/user/abcde#file-main-rs-L3-L8",
        ] {
            let link = Link::parse(url).unwrap();
            assert_eq!(link.lines, selection);
            assert_eq!(link.can_select_lines(), !url.starts_with("gist."));
            assert_eq!(Link::parse(&link.share_path).unwrap().lines, selection);
        }
        for url in [
            "hf.co/o/r/resolve/main/file#L3-L8",
            "hf.co/o/r/raw/main/file#L3-L8",
        ] {
            let link = Link::parse(url).unwrap();
            assert_eq!(link.lines, None);
            assert!(!link.can_select_lines());
        }
        let targets = Language::all()
            .take(MAX_LANGUAGES + 1)
            .map(|l| l.code)
            .collect::<Vec<_>>();
        let supported = targets[..MAX_LANGUAGES].join(",");
        assert!(Link::parse(&format!("/{supported}/x/jack/20")).is_some());
        assert!(Link::parse(&format!("/{}/x/jack/20", targets.join(","))).is_none());
    }

    #[test]
    fn translation_only_changes_the_share_path() {
        for (input, short) in [
            ("/sv,es/x.com/jack/status/20?s=19", "/sv,es/x/jack/20"),
            (
                "/SV/https://youtu.be/jNQXAC9IVRw?si=a&t=5",
                "/sv/jNQXAC9IVRw?t=5",
            ),
            ("/en/instagram.com/p/abc/?img_index=2", "/en/p/abc?i=2"),
            (
                "/ja,fr/bsky.app/profile/a.test/post/key",
                "/ja,fr/b/a.test/key",
            ),
        ] {
            let translated = Link::parse(input).unwrap();
            assert_eq!(translated.share_path, short);
            let again = Link::parse(short).unwrap();
            let original = Link::parse(&input[input[1..].find('/').unwrap() + 1..]).unwrap();
            assert_eq!(translated.languages, again.languages);
            assert_eq!(translated.post, original.post);
            assert_eq!(translated.original, original.original);
            assert_eq!(translated.media_index, original.media_index);
            assert_eq!(translated.start_seconds, original.start_seconds);
        }
        assert!(Link::parse("/sv/status/20").unwrap().languages.is_empty());
        for path in [
            "/xx/x/20",
            "/fr,fr/x/20",
            "/en,it,fr/x/20",
            "/fr/xx/20",
            "/fr/example.org/test",
        ] {
            assert!(Link::parse(path).is_none(), "{path}");
        }
    }

    #[test]
    fn canonical_links_round_trip() {
        for (input, expected) in [
            (
                "https://mobile.twitter.com/jack/status/20?s=20",
                "x.com/jack/status/20",
            ),
            (
                "HTTPS://WWW.X.COM:443/jack/status/20?s=19",
                "x.com/jack/status/20",
            ),
            ("/http://X.COM:80/jack/status/20", "x.com/jack/status/20"),
            ("/i/web/status/20", "x.com/i/status/20"),
            ("/https://x.com/jack/status/20", "x.com/jack/status/20"),
            (
                "/jNQXAC9IVRw?t=5",
                "www.youtube.com/watch?v=jNQXAC9IVRw&t=5s",
            ),
            (
                "fixvx.com/jack/status/20/photo/2",
                "x.com/jack/status/20/photo/2",
            ),
            (
                "www.instagram.com/name/reels/abc-_/?igsh=x",
                "www.instagram.com/reel/abc-_/",
            ),
            (
                "/p/abc/?img_index=2&igsh=abc",
                "www.instagram.com/p/abc/?img_index=2",
            ),
            (
                "/watch?v=jNQXAC9IVRw&si=1&t=1m2s",
                "www.youtube.com/watch?v=jNQXAC9IVRw&t=62s",
            ),
            (
                "https://youtu.be/jNQXAC9IVRw#t=23",
                "www.youtube.com/watch?v=jNQXAC9IVRw&t=23s",
            ),
            (
                "m.youtube.com/shorts/jNQXAC9IVRw?start=1h2m",
                "www.youtube.com/watch?v=jNQXAC9IVRw&t=3720s",
            ),
            (
                "/profile/BSky.app/post/abc",
                "bsky.app/profile/bsky.app/post/abc",
            ),
        ] {
            let link = Link::parse(input).unwrap();
            assert_eq!(link.original, format!("https://{expected}"));
            let parsed = Link::parse(&link.share_path).unwrap();
            assert_eq!(parsed.post, link.post);
            assert_eq!(parsed.share_path, link.share_path);
            assert_eq!(parsed.original, link.original);
            assert_eq!(parsed.media_index, link.media_index);
        }
    }

    #[test]
    fn compact_paths_keep_the_post_and_selected_media() {
        for (input, short, target) in [
            ("x.com/jack/status/20", "/x/jack/20", "x.com/jack/status/20"),
            (
                "https://x.com/jack/status/20/photo/4",
                "/x/jack/20/p4",
                "x.com/jack/status/20/photo/4",
            ),
            ("x.com/i/status/20", "/x/20", "x.com/i/status/20"),
            (
                "fixvx.com/FishAudio/status/2132520998893129946?s=19",
                "/x/FishAudio/2132520998893129946",
                "x.com/FishAudio/status/2132520998893129946",
            ),
            ("/x/status/20", "/x/x/20", "x.com/x/status/20"),
            (
                "x.com/status/status/20",
                "/x.com/status/status/20",
                "x.com/status/status/20",
            ),
            ("/x/p/20", "/p/20", "www.instagram.com/p/20/"),
            (
                "x.com/p/status/20",
                "/x.com/p/status/20",
                "x.com/p/status/20",
            ),
            (
                "x.com/name/status/123/photo/2",
                "/x/name/123/p2",
                "x.com/name/status/123/photo/2",
            ),
            (
                "x.com/name/status/123/video/1",
                "/x/name/123/v1",
                "x.com/name/status/123/video/1",
            ),
            (
                "instagram.com/reel/abc/",
                "/r/abc",
                "www.instagram.com/reel/abc/",
            ),
            (
                "instagram.com/p/abc/?img_index=2",
                "/p/abc?i=2",
                "www.instagram.com/p/abc/?img_index=2",
            ),
            (
                "youtube.com/shorts/jNQXAC9IVRw?t=1m5s",
                "/jNQXAC9IVRw?t=65",
                "www.youtube.com/watch?v=jNQXAC9IVRw&t=65s",
            ),
            (
                "bsky.app/profile/bsky.app/post/abc",
                "/b/bsky.app/abc",
                "bsky.app/profile/bsky.app/post/abc",
            ),
        ] {
            let from = Link::parse(input).unwrap();
            let to = Link::parse(short).unwrap();
            assert_eq!(from.share_path, short);
            assert_eq!(to.original, format!("https://{target}"));
            assert_eq!(to.post, from.post);
            assert_eq!(to.media_index, from.media_index);
            assert_eq!(to.share_path, short);
        }
    }

    #[test]
    fn reject_unknown_or_malformed_links() {
        for input in [
            "https://x.com.example.org/user/status/4",
            "https://localhost/p/abc",
            "https://x.com@evil.example/jack/status/20",
            "https://x.com/../jack/status/20",
            "ftp://x.com/jack/status/20",
            "https:///x.com/jack/status/20",
            "https://me@x.com/user/status/4",
            "https://instagram.com:8000/p/abc",
            "file:///etc/hosts",
            "//example.com",
            "/example.com/p/post",
            "/jack/status/000000000000000000000020",
            "/user/status/2/photo/5",
            "/x/name/12/v0",
            "/x/name/12/p5",
            "/x/notanid",
            "/x/name/12/p2/extra",
            "https://x.com/jack/status/20/photo/1/extra",
            "/r/abc?i=21",
            "/b/unknown/abc",
            "/p/a?img_index=0",
            "https://x.com/name/status/not-a-number",
            "/watch?v=hello",
            "/reel/abc%2Fdef",
            "https://youtu.be/abcdefghijk/extra",
            "bsky.app/profile/bob/post/123",
        ] {
            assert!(Link::parse(input).is_none(), "{input}");
        }
    }
}
