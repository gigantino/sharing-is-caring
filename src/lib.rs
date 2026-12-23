pub use edge::Sharing;
pub use sharing_links as link;
pub use sharing_links::LINK_LIMIT;

pub mod edge;
pub mod providers;
pub mod render;

pub const SHARE_FORM_LIMIT: usize = 4 * LINK_LIMIT;

pub fn received_share(form: &str) -> String {
    for field in ["url", "text", "title"] {
        let Some((_, text)) =
            url::form_urlencoded::parse(form.as_bytes()).find(|(k, _)| k == field)
        else {
            continue;
        };
        if let Some(link) = text.split_whitespace().find(|word| {
            word.len() <= LINK_LIMIT
                && word.split_once("://").is_some_and(|(scheme, rest)| {
                    !rest.is_empty()
                        && (scheme.eq_ignore_ascii_case("https")
                            || scheme.eq_ignore_ascii_case("http"))
                })
        }) {
            let path =
                percent_encoding::utf8_percent_encode(link, percent_encoding::NON_ALPHANUMERIC);
            return format!("/#share={path}");
        }
    }
    "/#share=".to_owned()
}

pub fn share_cache_control(crawler: Option<Crawler>) -> &'static str {
    if crawler.is_some() {
        "no-store"
    } else {
        "private, max-age=86400"
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Crawler {
    Preview,
    Discord,
    Slack,
    Telegram,
    OpenGraph,
}

impl Crawler {
    pub fn discord(self) -> bool {
        matches!(self, Self::Discord | Self::Preview)
    }

    pub fn from_user_agent(user_agent: &str) -> Option<Self> {
        let bytes = user_agent.as_bytes();
        let mut crawler = None;
        for (i, byte) in bytes.iter().enumerate() {
            let starts = |name: &str| {
                bytes[i..]
                    .get(..name.len())
                    .is_some_and(|s| s.eq_ignore_ascii_case(name.as_bytes()))
            };
            let matched = match byte.to_ascii_lowercase() {
                b'd' if starts("discordbot") => return Some(Self::Discord),
                b's' if starts("slackbot") => {
                    crawler = Some(Self::Slack);
                    continue;
                }
                b's' => starts("signalbot") || starts("skypeuripreview"),
                b't' if starts("telegrambot") => {
                    crawler = crawler.or(Some(Self::Telegram));
                    continue;
                }
                b't' => starts("twitterbot") || starts("teamsbot"),
                b'l' => starts("linkedinbot"),
                b'r' => starts("redditbot"),
                b'w' => starts("whatsapp"),
                b'f' => starts("facebookexternalhit"),
                b'm' => starts("matrix.org") || starts("mattermost"),
                b'e' => starts("embedly"),
                b'b' => starts("bluesky cardyb"),
                _ => false,
            };
            if matched && crawler.is_none() {
                crawler = Some(Self::OpenGraph);
            }
        }
        crawler
    }
}

pub fn preview_ttl(post: &link::Post, preview: Option<&providers::Preview>) -> u64 {
    let Some(preview) = preview else { return 15 };
    if preview.fallback {
        return 60;
    }
    if preview.research.is_some() {
        return 1800;
    }
    if preview
        .github
        .as_deref()
        .and_then(|d| d.repository.as_deref())
        .is_some_and(|r| r.partial)
    {
        return 60;
    }
    if let link::Post::GitHub(link::GitHub::File | link::GitHub::Commit, path) = post
        && let Some(rev) = path.split('/').nth(3)
        && rev.len() == 40
        && rev.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return 3600;
    }
    if matches!(post, link::Post::YouTube(_))
        && preview.counts.views.is_none()
        && preview.counts.likes.is_none()
    {
        return 60;
    }
    300
}

const TELEGRAM_VIDEO_LIMIT: u64 = 15 * 1024 * 1024;

pub async fn telegram_video<'a>(
    client: &providers::http::Client,
    link: &link::Link,
    preview: &'a providers::Preview,
    crawler: Crawler,
) -> Option<&'a str> {
    if crawler != Crawler::Telegram
        || !matches!(link.post, link::Post::Instagram(_))
        || !link.languages.is_empty()
    {
        return None;
    }
    let video = preview
        .attachment(link.media_index.unwrap_or(0))?
        .video
        .as_deref()?;
    let size = providers::http::size(client, video.parse().ok()?, 2000)
        .await
        .ok()?;
    (size <= TELEGRAM_VIDEO_LIMIT).then_some(video)
}

pub struct MediaRequest {
    pub post: link::Post,
    index: usize,
    video: bool,
}

impl MediaRequest {
    pub fn parse(code: &str, file: &str) -> Option<Self> {
        let post = link::Link::parse(&format!("/p/{code}"))?.post;
        if post != link::Post::Instagram(code.into()) {
            return None;
        }
        let (index, ext) = file.split_once('.')?;
        let index = index.parse().ok().filter(|&i| i < 20)?;
        let video = match ext {
            "mp4" => true,
            "jpg" => false,
            _ => return None,
        };
        Some(Self { post, index, video })
    }

    pub fn url<'a>(&self, preview: &'a providers::Preview) -> Option<&'a str> {
        let item = preview.media.get(self.index)?;
        if self.video {
            item.video.as_deref()
        } else {
            Some(&item.image)
        }
    }
}

#[test]
fn crawler_matching_ignores_ascii_case_and_keeps_client_priority() {
    use Crawler::{Discord, OpenGraph, Slack, Telegram};
    let detect = Crawler::from_user_agent;
    assert!(detect("Å TwitterBot / SlackBot / DiscordBot") == Some(Discord));
    assert!(detect("SLACKBOT WhatsApp") == Some(Slack));
    assert!(detect("TelegramBot (like TwitterBot)") == Some(Telegram));
    assert!(detect("client/1.0 bLuEsKy CaRdYb") == Some(OpenGraph));
    assert!(detect("Mozilla/5.0 (Android) Slack/26.1").is_none());
}
