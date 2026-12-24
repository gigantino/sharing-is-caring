pub mod github;
#[cfg(test)]
mod github_tests;
mod huggingface;
mod research;
mod shared;
pub use github::{GitHub, Lines};
pub use huggingface::Hub;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
pub use research::{Research, doi_path};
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
    SoundCloud(String),
    Reddit(String),
    Research(Research, String),
    TikTok(String),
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
            | Self::Reddit(_)
            | Self::Research(..)
            | Self::SoundCloud(_)
            | Self::TikTok(_)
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
            Self::Reddit(_) => "Reddit",
            Self::SoundCloud(_) => "SoundCloud",
            Self::TikTok(_) => "TikTok",
            Self::Research(site, _) => site.site(),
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
    fn new(post: Post, original: String, share_path: String) -> Self {
        Self {
            post,
            original,
            share_path,
            languages: Vec::new(),
            file: None,
            lines: None,
            media_index: None,
            start_seconds: None,
        }
    }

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
        let (source, languages) = parse_input(input)?;
        Some(Self::source(source)?.with_languages(languages))
    }

    pub fn with_languages(mut self, languages: Vec<Language>) -> Self {
        if !languages.is_empty() && self.post.can_translate() {
            self.share_path.insert_str(0, &language_prefix(&languages));
            self.languages = languages;
        }
        self
    }

    fn source(input: &str) -> Option<Self> {
        let share = input.starts_with('/');
        let rest = input.strip_prefix('/').unwrap_or(input);
        let (rest, fragment) = rest
            .split_once('#')
            .map_or((rest, None), |(p, f)| (p, Some(f)));
        let (path, params) = rest.split_once('?').unwrap_or((rest, ""));
        let mut parts = [""; 9];
        let mut len = 0;
        for part in path.trim_end_matches('/').splitn(parts.len(), '/') {
            *parts.get_mut(len)? = part;
            len += 1;
        }
        let segments = &parts[..len];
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
            [host, tail @ ..] if host.contains('.') && !host.starts_with('@') => Self::platform(
                host.strip_suffix(":443").unwrap_or(host),
                tail,
                params,
                fragment,
            ),
            _ if !share => None,
            ["hf", path @ ..] if !matches!(path, ["status" | "statuses", _]) => {
                huggingface::link(path, params, fragment)
            }
            ["sc", artist, ..] if !collides_with_domain_route(artist) => {
                Self::soundcloud(&segments[1..], params, fragment)
            }
            ["tt", id] => Self::tiktok(&["@", "video", id]),
            ["tt", user, id] if !collides_with_domain_route(user) => {
                Self::tiktok(&[&format!("@{user}"), "video", id])
            }
            ["tt", user, "photo", id] if !collides_with_domain_route(user) => {
                Self::tiktok(&[&format!("@{user}"), "photo", id])
            }
            [user, "video" | "photo", _] if user.starts_with('@') => Self::tiktok(segments),
            ["gh", path @ ..] => github::link(path, params, fragment, true),
            ["gist", path @ ..] => github::gist(path, params, fragment),
            ["x", id] => Self::x(&["status", id]),
            ["x", user, id] if !collides_with_domain_route(user) => Self::x(&[user, "status", id]),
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
            ["rd", id] => Self::reddit(id, None),
            ["rd", id, "comment", comment] => Self::reddit(id, Some(comment)),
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
            ["abs" | "html" | "pdf", _, ..] => research::short("arxiv", segments, params, fragment),
            ["overview", _, ..] => research::short("alpha", segments, params, fragment),
            [alias, tail @ ..] => research::short(alias, tail, params, fragment),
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
        if let ("redd.it", [id]) = (host, path) {
            return Self::reddit(id, None);
        }
        if reddit_host(host) {
            let path = match path {
                ["r", sub, rest @ ..] if handle(sub, 24, "_") => rest,
                _ => path,
            };
            return match path {
                ["comments", id] => Self::reddit(id, None),
                ["comments", id, slug] if reddit_slug(slug) => Self::reddit(id, None),
                ["comments", id, slug, comment] if reddit_slug(slug) => {
                    Self::reddit(id, Some(comment))
                }
                _ => None,
            };
        }
        if let Some(site) = host.strip_suffix(".chatgpt.site") {
            return if path.is_empty() {
                Share::Site.link(site)
            } else {
                None
            };
        }
        if matches!(
            host,
            "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com"
        ) {
            return Self::soundcloud(path, params, fragment);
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
            "tiktok.com" | "m.tiktok.com" => Self::tiktok(path),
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
            _ => research::platform(host, path, params, fragment),
        }
    }

    fn reddit(id: &str, comment: Option<&str>) -> Option<Self> {
        if !handle(id, 16, "") {
            return None;
        }
        let mut path = id.to_ascii_lowercase();
        if let Some(comment) = comment {
            if !handle(comment, 16, "") {
                return None;
            }
            path.push_str("/comment/");
            path.push_str(&comment.to_ascii_lowercase());
        }
        let original = format!("https://www.reddit.com/comments/{path}");
        let share_path = format!("/rd/{path}");
        Some(Self::new(Post::Reddit(path), original, share_path))
    }

    fn soundcloud(parts: &[&str], params: &str, fragment: Option<&str>) -> Option<Self> {
        if !matches!(parts, [_, _] | [_, _, _])
            || !parts.iter().all(|s| handle(s, 255, "-_"))
            || secret_token(params)
        {
            return None;
        }
        let mut path = parts.join("/");
        path.make_ascii_lowercase();
        let (artist, item) = path.split_once('/')?;
        const ROUTES: &str = "discover stream upload search charts you settings messages notifications
            people tags stations pages signin signup logout apps mobile go creators pro oembed popular
            feed stats jobs imprint terms-of-use for sets";
        const TABS: &str = "tracks sets albums reposts likes following followers comments
            popular-tracks spotlight recommended";
        if ROUTES.split_ascii_whitespace().any(|route| route == artist)
            || TABS.split_ascii_whitespace().any(|tab| tab == item)
            || (parts.len() == 3 && !item.starts_with("sets/"))
        {
            return None;
        }
        let prefix = if collides_with_domain_route(artist) {
            "soundcloud.com"
        } else {
            "sc"
        };
        let original = format!("https://soundcloud.com/{path}");
        let share_path = format!("/{prefix}/{path}");
        let mut link = Self::new(Post::SoundCloud(path), original, share_path);
        if let Some(t) = soundcloud_time(params, fragment) {
            link.start_track(t);
        }
        Some(link)
    }

    fn start_track(&mut self, seconds: u32) {
        if !matches!(&self.post, Post::SoundCloud(path) if !path.contains("/sets/")) {
            return;
        }
        if let Some(i) = self.original.find('#') {
            self.original.truncate(i);
        }
        if let Some(i) = self.share_path.find('?') {
            self.share_path.truncate(i);
        }
        self.start_seconds = Some(seconds);
        self.original
            .push_str(&format!("#t={}", playback_time(seconds)));
        self.share_path.push_str(&format!("?t={seconds}"));
    }

    fn x(path: &[&str]) -> Option<Self> {
        let (user, id, rest) = match path {
            [user, "status" | "statuses", id, tail @ ..] if handle(user, 15, "_") => {
                (*user, *id, tail)
            }
            ["i", "web", "status", id, tail @ ..] | ["status", id, tail @ ..] => ("i", *id, tail),
            _ => return None,
        };
        if !numeric_id(id) {
            return None;
        }
        let mut original = format!("https://x.com/{user}/status/{id}");
        let share_path;
        let mut media_index = None;
        match rest {
            [] if user == "i" => share_path = format!("/x/{id}"),
            [] if collides_with_domain_route(user) => {
                share_path = format!("/x.com/{user}/status/{id}")
            }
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
            media_index,
            ..Self::new(Post::X(id.into()), original, share_path)
        })
    }

    fn tiktok(path: &[&str]) -> Option<Self> {
        let (user, kind, id) = match path {
            ["share", "video", id] => ("", "video", *id),
            [user, kind @ ("video" | "photo"), id] => (user.strip_prefix('@')?, *kind, *id),
            ["v", page] => ("", "video", page.strip_suffix(".html")?),
            _ => return None,
        };
        if !numeric_id(id) || (!user.is_empty() && !handle(user, 24, "._")) {
            return None;
        }
        let kind = if user.is_empty() { "video" } else { kind };
        let original = format!("https://www.tiktok.com/@{user}/{kind}/{id}");
        let share_path = if user.is_empty() {
            format!("/tt/{id}")
        } else if collides_with_domain_route(user) {
            format!("/tiktok.com/@{user}/{kind}/{id}")
        } else if kind == "photo" {
            format!("/tt/{user}/photo/{id}")
        } else {
            format!("/tt/{user}/{id}")
        };
        Some(Self::new(Post::TikTok(id.into()), original, share_path))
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
            media_index,
            ..Self::new(Post::Instagram(code.into()), original, share_path)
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
        let mut append = |key: &str, value: &str| {
            let pair = format!("{key}={value}");
            original.push('&');
            original.push_str(&pair);
            share_path.push(if share_path.contains('?') { '&' } else { '?' });
            share_path.push_str(&pair);
        };
        if let Some(list) = query(params, "list").filter(|s| handle(s, 128, "_-")) {
            append("list", &list);
            if let Some(n) = query(params, "index").and_then(|v| index(&v, 100_000)) {
                append("index", &n.to_string());
            }
        }
        if let Some(comment) = query(params, "lc").filter(|s| handle(s, 128, "._-")) {
            append("lc", &comment);
        }
        Some(Self {
            start_seconds,
            ..Self::new(Post::YouTube(id), original, share_path)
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
        Some(Self::new(
            Post::Bluesky {
                actor,
                key: key.to_string(),
            },
            original,
            share_path,
        ))
    }
}

fn parse_input(input: &str) -> Option<(&str, Vec<Language>)> {
    let input = input.trim();
    if input.len() > LINK_LIMIT
        || input
            .bytes()
            .any(|b| matches!(b, b'\\' | b'\r' | b'\n' | b'\t'))
    {
        return None;
    }
    if let Some((prefix, path)) = input.strip_prefix('/').and_then(|s| s.split_once('/'))
        && (prefix.len() == 2 || prefix.contains(','))
        && !matches!(prefix, "gh" | "hf" | "sc" | "rd")
        && !path.starts_with("status/")
        && !path.starts_with("statuses/")
        && let Some(languages) = targets(prefix)
    {
        return Some((&input[1 + prefix.len()..], languages));
    }
    Some((input, Vec::new()))
}

fn language_prefix(languages: &[Language]) -> String {
    let mut prefix = String::new();
    for language in languages {
        prefix.push(if prefix.is_empty() { '/' } else { ',' });
        prefix.push_str(language.code);
    }
    prefix
}

fn secret_token(params: &str) -> bool {
    form_urlencoded::parse(params.as_bytes())
        .any(|(key, _)| key.eq_ignore_ascii_case("secret_token"))
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ShortKind {
    SoundCloud,
    Reddit,
    TikTok,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Short {
    pub kind: ShortKind,
    pub url: String,
    pub languages: Vec<Language>,
    pub start_seconds: Option<u32>,
}

impl Short {
    pub fn apply(&self, mut link: Link) -> Link {
        if let Some(t) = self.start_seconds {
            link.start_track(t);
        }
        link.with_languages(self.languages.clone())
    }

    pub fn parse(input: &str) -> Option<Self> {
        let (input, languages) = parse_input(input)?;
        let input = input.strip_prefix('/').unwrap_or(input);
        let (input, fragment) = input
            .split_once('#')
            .map_or((input, None), |(p, f)| (p, Some(f)));
        let (path, params) = input.split_once('?').unwrap_or((input, ""));
        let (rest, port) = match path.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => (rest, ":80"),
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => (rest, ":443"),
            Some(_) => return None,
            None => (path, ":443"),
        };
        let (host, path) = rest.split_once('/')?;
        let host = host.strip_suffix(port).unwrap_or(host);
        let path = path.strip_suffix('/').unwrap_or(path);
        if reddit_host(&host.to_ascii_lowercase()) {
            let (sub, token) = path.strip_prefix("r/")?.split_once("/s/")?;
            if !handle(sub, 24, "_") || !handle(token, 32, "-_") {
                return None;
            }
            return Some(Self {
                kind: ShortKind::Reddit,
                url: format!("https://www.reddit.com/r/{sub}/s/{token}"),
                languages,
                start_seconds: None,
            });
        }
        let tiktok = match host.to_ascii_lowercase().as_str() {
            host @ ("vm.tiktok.com" | "vt.tiktok.com") => Some((format!("https://{host}/"), path)),
            "tiktok.com" | "www.tiktok.com" | "m.tiktok.com" => {
                let token = path.strip_prefix("t/")?;
                Some(("https://www.tiktok.com/t/".to_owned(), token))
            }
            _ => None,
        };
        if let Some((base, token)) = tiktok {
            return handle(token, 32, "").then(|| Self {
                kind: ShortKind::TikTok,
                url: base + token,
                languages,
                start_seconds: None,
            });
        }
        if !host.eq_ignore_ascii_case("on.soundcloud.com")
            || !handle(path, 64, "-_")
            || secret_token(params)
        {
            return None;
        }
        Some(Self {
            kind: ShortKind::SoundCloud,
            url: format!("https://on.soundcloud.com/{path}"),
            languages,
            start_seconds: soundcloud_time(params, fragment),
        })
    }
}

#[cfg(feature = "browser")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn resolve_input(input: &str) -> Option<String> {
    let mut short = Short::parse(input)?;
    if let Some(t) = short.start_seconds {
        short.url.push_str(&format!("?t={t}"));
    }
    if short.languages.is_empty() {
        return Some(short.url);
    }
    Some(format!(
        "{}/{}",
        language_prefix(&short.languages),
        short.url
    ))
}

fn reddit_host(host: &str) -> bool {
    matches!(
        host,
        "reddit.com" | "www.reddit.com" | "old.reddit.com" | "np.reddit.com" | "m.reddit.com"
    )
}

fn reddit_slug(slug: &str) -> bool {
    percent_decode_str(slug).decode_utf8().is_ok_and(|s| {
        s.len() <= 255
            && !matches!(s.as_ref(), "" | "." | "..")
            && !s
                .bytes()
                .any(|b| b.is_ascii_control() || matches!(b, b'/' | b'\\'))
    })
}

fn collides_with_domain_route(user: &str) -> bool {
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

fn numeric_id(id: &str) -> bool {
    id.len() <= 20
        && !id.starts_with('0')
        && id.bytes().all(|b| b.is_ascii_digit())
        && id.parse::<u64>().is_ok()
}

fn video_id(id: &str) -> bool {
    id.len() == 11 && handle(id, 11, "-_")
}

fn index(s: &str, max: usize) -> Option<usize> {
    s.parse().ok().filter(|n| (1..=max).contains(n))
}

pub fn playback_time(seconds: u32) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

fn soundcloud_time(params: &str, fragment: Option<&str>) -> Option<u32> {
    let raw = fragment
        .and_then(|s| query(s, "t"))
        .or_else(|| query(params, "t"))?;
    let seconds = if raw.contains(':') {
        let mut fields = raw.split(':');
        let mut total = fields.next()?.parse::<u32>().ok()?;
        for (i, field) in fields.enumerate() {
            let n = field.parse::<u32>().ok()?;
            if i >= 2 || field.len() != 2 || n >= 60 {
                return None;
            }
            total = total.checked_mul(60)?.checked_add(n)?;
        }
        total
    } else {
        timestamp(&raw)?
    };
    (seconds > 0).then_some(seconds)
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
fn fixture<const N: usize>(row: &str) -> [&str; N] {
    let mut fields = row.split('|').map(str::trim);
    let values = std::array::from_fn(|_| fields.next().unwrap());
    assert!(fields.next().is_none(), "{row}");
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reddit_posts_use_only_the_lowercase_id() {
        for input in [
            "https://Reddit.com:443/comments/Ab12",
            "www.reddit.com/comments/Ab12/slug",
            "old.reddit.com/r/Ask_1/comments/Ab12",
            "np.reddit.com/r/rust/comments/Ab12/%E6%97%A5",
            "http://m.reddit.com:80/r/rust/comments/Ab12/title",
            "REDD.IT/Ab12",
            "/rd/Ab12",
        ] {
            let link = Link::parse(&format!("{input}/?utm_source=x&share_id=y#frag")).unwrap();
            assert_eq!(link.post, Post::Reddit("ab12".into()));
            assert_eq!(link.share_path, "/rd/ab12");
            assert_eq!(link.original, "https://www.reddit.com/comments/ab12");
            let translated =
                Link::parse(&format!("/sv,es/{}", input.trim_start_matches('/'))).unwrap();
            assert_eq!(translated.share_path, "/sv,es/rd/ab12");
        }
        let unicode = "日".repeat(40);
        let encoded = "%E6%97%A5".repeat(40);
        for slug in [unicode, encoded] {
            assert_eq!(
                Link::parse(&format!(
                    "https://www.reddit.com/r/rust/comments/1mwoziq/{slug}/"
                ))
                .unwrap()
                .share_path,
                "/rd/1mwoziq"
            );
        }
        assert!(
            Link::parse(&format!(
                "https://www.reddit.com/comments/1/{}",
                "a".repeat(256)
            ))
            .is_none()
        );
        assert!(targets("rd").is_none());
        for (input, path) in [
            ("/r/173399", "/r/173399"),
            ("/rd/status/20", "/x/rd/20"),
            ("/rd/p/abc", "/p/abc"),
        ] {
            assert_eq!(Link::parse(input).unwrap().share_path, path);
        }
    }

    #[test]
    fn reddit_comments_keep_their_own_post_key_and_public_permalink() {
        for path in [
            "https://www.reddit.com/r/rust/comments/173399/comment/AbC1234/?utm_source=app",
            "reddit.com/r/rust/comments/173399/slug/abc1234",
            "old.reddit.com/comments/173399/_/abc1234/",
            "/rd/173399/comment/abc1234",
        ] {
            let link = Link::parse(path).unwrap();
            assert_eq!(link.post, Post::Reddit("173399/comment/abc1234".into()));
            assert_eq!(link.share_path, "/rd/173399/comment/abc1234");
            assert_eq!(
                link.original,
                "https://www.reddit.com/comments/173399/comment/abc1234"
            );
            assert_eq!(Link::parse(&link.original).unwrap().post, link.post);
        }
    }

    #[test]
    fn reddit_rejects_invalid_post_and_comment_paths() {
        for input in [
            "reddit.com/r/rust/comments/173399/slug/a-b",
            "reddit.com/r/rust/comments/173399/slug/abc/def",
            "reddit.com/comments/173399/../abc123",
            "/rd/173399/comment/aa%2fbb",
            "reddit.com/r/rust",
            "reddit.com/u/spez",
            "reddit.com/r/rust/wiki/index",
            "reddit.com/comments/",
            "reddit.com/comments/12345678901234567",
            "reddit.com/comments/a-b",
            "reddit.com/r/bad-sub/comments/1",
            "reddit.com/comments/1/.",
            "reddit.com/comments/1/..",
            "reddit.com/comments/1/a%2Fb",
            "reddit.com/comments/1/%5c",
            "reddit.com/comments/1/%00",
            "redd.it/",
            "redd.it/id/slug",
            "www.redd.it/123",
        ] {
            assert!(Link::parse(input).is_none(), "{input}");
        }
    }

    #[test]
    fn reddit_app_links_need_server_resolution() {
        for host in [
            "www.reddit.com",
            "/Reddit.com",
            "http://old.reddit.com:80",
            "https://np.reddit.com:443",
            "/sv,es/m.reddit.com",
        ] {
            let input = format!("{host}/r/Comics/s/TjDGhcl22d/?share_id=x&utm_source=y#frag");
            let short = Short::parse(&input).unwrap();
            assert_eq!(short.kind, ShortKind::Reddit);
            assert_eq!(short.url, "https://www.reddit.com/r/Comics/s/TjDGhcl22d");
            assert_eq!(
                short.languages.len(),
                if host.starts_with("/sv") { 2 } else { 0 }
            );
            assert!(Link::parse(&input).is_none());
            assert!(destination(&input, "Mozilla").is_none());
        }
        for input in [
            "reddit.com/r/rust/s/",
            "reddit.com/r/rust/s/a.b",
            "reddit.com/r/rust/s/123456789012345678901234567890123",
            "reddit.com/r/rust/s/a/b",
            "reddit.com/r/bad-sub/s/a",
            "evil.test/r/rust/s/a",
            "https://reddit.com:80/r/rust/s/a",
        ] {
            assert!(Short::parse(input).is_none(), "{input}");
        }
    }

    #[test]
    fn tiktok_posts_drop_tracking_and_keep_the_author_when_known() {
        const ID: &str = "6718335390845095173";
        for [input, short, target] in [
            "https://www.tiktok.com/@scout2015/video/ID?is_from_webapp=1&_t=x#a | /tt/scout2015/ID | @scout2015/video/ID",
            "http://M.TikTok.com:80/@a.b_c/video/ID/ | /tt/a.b_c/ID | @a.b_c/video/ID",
            "tiktok.com/@hull/photo/ID?_r=1&_d=secret | /tt/hull/photo/ID | @hull/photo/ID",
            "/@scout2015/video/ID | /tt/scout2015/ID | @scout2015/video/ID",
            "/@a.b_c/video/ID | /tt/a.b_c/ID | @a.b_c/video/ID",
            "/sv/@a.b_c/photo/ID | /sv/tt/a.b_c/photo/ID | @a.b_c/photo/ID",
            "https://www.tiktok.com/@/video/ID?u_code=x&share_item_id=1 | /tt/ID | @/video/ID",
            "https://www.tiktok.com/@/photo/ID | /tt/ID | @/video/ID",
            "www.tiktok.com/share/video/ID | /tt/ID | @/video/ID",
            "m.tiktok.com/v/ID.html?u_code=x | /tt/ID | @/video/ID",
            "tiktok.com/@reel/video/ID | /tiktok.com/@reel/video/ID | @reel/video/ID",
            "/sv,es/tiktok.com/@hull/photo/ID | /sv,es/tt/hull/photo/ID | @hull/photo/ID",
        ]
        .map(crate::fixture)
        {
            let link = Link::parse(&input.replace("ID", ID)).expect(input);
            assert_eq!(link.post, Post::TikTok(ID.into()), "{input}");
            assert_eq!(link.share_path, short.replace("ID", ID));
            let original = format!("https://www.tiktok.com/{}", target.replace("ID", ID));
            assert_eq!(link.original, original);
            let parsed = Link::parse(&link.share_path).unwrap();
            assert_eq!(parsed.original, original);
            assert_eq!(parsed.share_path, link.share_path);
        }
        assert_eq!(Link::parse("/tt/status/20").unwrap().share_path, "/x/tt/20");
        assert_eq!(Link::parse("/tt/p/abc").unwrap().share_path, "/p/abc");
    }

    #[test]
    fn tiktok_rejects_profiles_live_streams_and_malformed_posts() {
        for input in [
            "tiktok.com/@scout2015",
            "tiktok.com/@scout2015/live",
            "tiktok.com/scout2015/video/123",
            "tiktok.com/@scout2015/video/",
            "tiktok.com/@scout2015/video/0123",
            "tiktok.com/@scout2015/video/12a",
            "tiktok.com/@scout2015/video/123/extra",
            "tiktok.com/@a%2Fb/video/123",
            "tiktok.com/@1234567890123456789012345/video/123",
            "tiktok.com/v/123",
            "tiktok.com/tag/cats",
            "tiktok.com/music/song-123",
            "tiktok.com.evil.test/@a/video/123",
            "/tt/scout2015",
        ] {
            assert!(Link::parse(input).is_none(), "{input}");
            assert!(Short::parse(input).is_none(), "{input}");
        }
    }

    #[test]
    fn tiktok_app_links_need_server_resolution() {
        for (input, url) in [
            (
                "https://vm.tiktok.com/ZMBW4hGqy/?_r=1",
                "https://vm.tiktok.com/ZMBW4hGqy",
            ),
            (
                "/sv,es/VT.tiktok.com/ZS4YoeRv2",
                "https://vt.tiktok.com/ZS4YoeRv2",
            ),
            (
                "http://tiktok.com:80/t/ZTabc/",
                "https://www.tiktok.com/t/ZTabc",
            ),
            (
                "https://www.tiktok.com/t/ZTabc?a=b#c",
                "https://www.tiktok.com/t/ZTabc",
            ),
        ] {
            let short = Short::parse(input).unwrap();
            assert_eq!(short.kind, ShortKind::TikTok);
            assert_eq!(short.url, url);
            assert_eq!(
                short.languages.len(),
                if input.starts_with("/sv") { 2 } else { 0 }
            );
            assert!(Link::parse(input).is_none());
        }
        for input in [
            "vm.tiktok.com/",
            "vm.tiktok.com/a/b",
            "vm.tiktok.com/a.b",
            "tiktok.com/t/",
            "tiktok.com/ZTabc",
            "evil.vm.tiktok.com/abc",
            "https://vm.tiktok.com:80/abc",
        ] {
            assert!(Short::parse(input).is_none(), "{input}");
        }
    }

    #[test]
    fn soundcloud_links_round_trip_without_tracking() {
        assert!(targets("sc").is_none());
        for host in [
            "https://SoundCloud.com:443",
            "www.soundcloud.com",
            "m.soundcloud.com",
            "/sc",
        ] {
            for path in ["Forss/FlickerMood", "ArTist/SETS/Mix_1-2"] {
                let input = format!("{host}/{path}/?utm_source=x&si=1#fragment");
                let link = Link::parse(&input).unwrap();
                let path = path.to_ascii_lowercase();
                assert_eq!(link.post, Post::SoundCloud(path.clone()));
                assert_eq!(link.original, format!("https://soundcloud.com/{path}"));
                assert_eq!(link.share_path, format!("/sc/{path}"));
                let translated = Link::parse(&format!("/sv,es{}", link.share_path)).unwrap();
                assert_eq!(translated.share_path, format!("/sv,es/sc/{path}"));
                assert_eq!(translated.post, link.post);
            }
        }
        for route in ["status", "statuses"] {
            assert_eq!(
                Link::parse(&format!("/sc/{route}/20")).unwrap().post,
                Post::X("20".into())
            );
        }
        for route in ["p", "reel"] {
            assert_eq!(
                Link::parse(&format!("/sc/{route}/abc")).unwrap().post,
                Post::Instagram("abc".into())
            );
        }
        let link = Link::parse("https://soundcloud.com/status/track").unwrap();
        assert_eq!(link.share_path, "/soundcloud.com/status/track");
        assert_eq!(Link::parse(&link.share_path).unwrap().post, link.post);
    }

    #[test]
    fn soundcloud_moments_survive_shortening_and_app_resolution() {
        for input in [
            "https://soundcloud.com/Forss/Flickermood?si=discard#t=1:23",
            "m.soundcloud.com/forss/flickermood?t=1%3A23",
            "/sc/forss/flickermood?t=83",
        ] {
            let link = Link::parse(input).unwrap();
            assert_eq!(
                link.original,
                "https://soundcloud.com/forss/flickermood#t=1:23"
            );
            assert_eq!(link.share_path, "/sc/forss/flickermood?t=83");
            assert_eq!(link.post, Post::SoundCloud("forss/flickermood".into()));
            assert_eq!(link.start_seconds, Some(83));
        }
        let short = Short::parse("/sv/on.soundcloud.com/AbC?si=ignored#t=1:02:03").unwrap();
        assert_eq!(short.url, "https://on.soundcloud.com/AbC");
        let link = short.apply(Link::parse("/sc/forss/flickermood?t=5").unwrap());
        assert_eq!(link.share_path, "/sv/sc/forss/flickermood?t=3723");
        assert!(link.original.ends_with("#t=1:02:03"));
        assert_eq!(
            short
                .apply(Link::parse("/sc/forss/sets/soulhack").unwrap())
                .share_path,
            "/sv/sc/forss/sets/soulhack"
        );
        for bad in [
            "0",
            "-1",
            "1:60",
            "1:2:3:4",
            "4294967295:59",
            "1:02javascript:foo",
        ] {
            assert_eq!(
                Link::parse(&format!("/sc/a/b?t={bad}")).unwrap().share_path,
                "/sc/a/b"
            );
        }
    }

    #[test]
    fn youtube_keeps_playlist_and_linked_comment_without_splitting_the_video_key() {
        let video =
            Link::parse("youtu.be/jNQXAC9IVRw?si=x&list=PLabc-1_&t=1m5s&index=03&lc=Ugj-xyz.123")
                .unwrap();
        assert_eq!(
            video.share_path,
            "/jNQXAC9IVRw?t=65&list=PLabc-1_&index=3&lc=Ugj-xyz.123"
        );
        let reparsed = Link::parse(&video.share_path).unwrap();
        assert_eq!(video.post, Post::YouTube("jNQXAC9IVRw".into()));
        assert_eq!(video.original, reparsed.original);
        assert_eq!(
            video.into_destination("iPhone"),
            "https://m.youtube.com/watch?v=jNQXAC9IVRw&t=65s&list=PLabc-1_&index=3&lc=Ugj-xyz.123"
        );
        assert_eq!(
            Link::parse("/jNQXAC9IVRw?list=abc%26si%3Dx&index=2&lc=xyz%22")
                .unwrap()
                .share_path,
            "/jNQXAC9IVRw"
        );
    }

    #[test]
    fn soundcloud_rejects_secret_links_profiles_and_invalid_paths() {
        for path in [
            "artist/track/s-abc",
            "artist/sets/name/s-abc",
            "artist/track?secret_token=abc",
            "artist/track?secret_token=",
            "artist/track?secret_token",
            "artist/sets/name?utm_source=x&SECRET_TOKEN=1",
            "artist/track?secret%5ftoken=1&secret_token=",
            "forss",
            "forss/tracks",
            "forss/Sets",
            "forss/likes",
            "discover/sets",
            "sets/foo",
            "search/song",
            "a/b/c",
            "a/b%2Fc",
            "a/%5C",
            "a/b%00",
            "a/.",
            "../b",
            "a//b",
        ] {
            for host in ["https://soundcloud.com", "/sc"] {
                assert!(
                    Link::parse(&format!("{host}/{path}")).is_none(),
                    "{host}/{path}"
                );
            }
        }
    }

    #[test]
    fn soundcloud_short_links_need_server_resolution() {
        for input in [
            "on.soundcloud.com/Ab_-1",
            "/on.soundcloud.com/Ab_-1",
            "http://on.soundcloud.com:80/Ab_-1",
            " https://ON.Soundcloud.com:443/Ab_-1/?utm_source=x#fragment ",
            "/SV,es/https://on.soundcloud.com/Ab_-1?si=x",
        ] {
            let short = Short::parse(input).unwrap();
            assert_eq!(short.url, "https://on.soundcloud.com/Ab_-1");
            assert_eq!(
                short.languages,
                if input.starts_with("/SV") {
                    targets("sv,es").unwrap()
                } else {
                    vec![]
                }
            );
            assert!(Link::parse(input).is_none());
            assert!(destination(input, "Mozilla").is_none());
        }
        for input in [
            "on.soundcloud.com/",
            "on.soundcloud.com/a.b",
            "on.soundcloud.com/a/b",
            "on.soundcloud.com/a?secret_token=1",
            "on.soundcloud.com/a?x&%53ecret_token",
            "https://on.soundcloud.com:80/a",
            "evil.on.soundcloud.com/a",
            "/sv,sv/on.soundcloud.com/a",
            &format!("on.soundcloud.com/{}", "a".repeat(65)),
        ] {
            assert!(Short::parse(input).is_none(), "{input}");
        }
    }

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
        for [input, short] in [
            "/sv,es/x.com/jack/status/20?s=19 | /sv,es/x/jack/20",
            "/SV/https://youtu.be/jNQXAC9IVRw?si=a&t=5 | /sv/jNQXAC9IVRw?t=5",
            "/en/instagram.com/p/abc/?img_index=2 | /en/p/abc?i=2",
            "/ja,fr/bsky.app/profile/a.test/post/key | /ja,fr/b/a.test/key",
        ]
        .map(crate::fixture)
        {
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
        for [input, expected] in [
            "https://mobile.twitter.com/jack/status/20?s=20 | x.com/jack/status/20",
            "HTTPS://WWW.X.COM:443/jack/status/20?s=19 | x.com/jack/status/20",
            "/http://X.COM:80/jack/status/20 | x.com/jack/status/20",
            "/i/web/status/20 | x.com/i/status/20",
            "/https://x.com/jack/status/20 | x.com/jack/status/20",
            "/jNQXAC9IVRw?t=5 | www.youtube.com/watch?v=jNQXAC9IVRw&t=5s",
            "fixvx.com/jack/status/20/photo/2 | x.com/jack/status/20/photo/2",
            "www.instagram.com/name/reels/abc-_/?igsh=x | www.instagram.com/reel/abc-_/",
            "/p/abc/?img_index=2&igsh=abc | www.instagram.com/p/abc/?img_index=2",
            "/watch?v=jNQXAC9IVRw&si=1&t=1m2s | www.youtube.com/watch?v=jNQXAC9IVRw&t=62s",
            "https://youtu.be/jNQXAC9IVRw#t=23 | www.youtube.com/watch?v=jNQXAC9IVRw&t=23s",
            "m.youtube.com/shorts/jNQXAC9IVRw?start=1h2m | www.youtube.com/watch?v=jNQXAC9IVRw&t=3720s",
            "/profile/BSky.app/post/abc | bsky.app/profile/bsky.app/post/abc",
        ]
        .map(crate::fixture)
        {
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
        for [input, short, target] in [
            "x.com/jack/status/20 | /x/jack/20 | x.com/jack/status/20",
            "https://x.com/jack/status/20/photo/4 | /x/jack/20/p4 | x.com/jack/status/20/photo/4",
            "x.com/i/status/20 | /x/20 | x.com/i/status/20",
            "fixvx.com/FishAudio/status/2132520998893129946?s=19
             | /x/FishAudio/2132520998893129946
             | x.com/FishAudio/status/2132520998893129946",
            "/x/status/20 | /x/x/20 | x.com/x/status/20",
            "x.com/status/status/20 | /x.com/status/status/20 | x.com/status/status/20",
            "/x/p/20 | /p/20 | www.instagram.com/p/20/",
            "x.com/p/status/20 | /x.com/p/status/20 | x.com/p/status/20",
            "x.com/name/status/123/photo/2 | /x/name/123/p2 | x.com/name/status/123/photo/2",
            "x.com/name/status/123/video/1 | /x/name/123/v1 | x.com/name/status/123/video/1",
            "instagram.com/reel/abc/ | /r/abc | www.instagram.com/reel/abc/",
            "instagram.com/p/abc/?img_index=2 | /p/abc?i=2 | www.instagram.com/p/abc/?img_index=2",
            "youtube.com/shorts/jNQXAC9IVRw?t=1m5s
             | /jNQXAC9IVRw?t=65
             | www.youtube.com/watch?v=jNQXAC9IVRw&t=65s",
            "bsky.app/profile/bsky.app/post/abc | /b/bsky.app/abc | bsky.app/profile/bsky.app/post/abc",
        ]
        .map(crate::fixture)
        {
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
