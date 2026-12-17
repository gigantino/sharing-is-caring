pub use edge::Sharing;
pub use sharing_links as link;
pub use sharing_links::LINK_LIMIT;

pub mod edge;
pub mod providers;
pub mod render;

// Only the visitor's browser may reuse a deterministic redirect. Crawlers
// must be able to retry a missing preview as soon as the source recovers.
pub fn share_cache_control(crawler: Option<Crawler>) -> &'static str {
    if crawler.is_some() {
        "no-store"
    } else {
        "private, max-age=86400"
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Crawler {
    Discord,
    Slack,
    OpenGraph,
}

impl Crawler {
    pub fn from_user_agent(user_agent: &str) -> Option<Self> {
        let ua = user_agent.to_ascii_lowercase();
        if ua.contains("bot") {
            if ua.contains("discordbot") {
                return Some(Self::Discord);
            }
            if ua.contains("slackbot") {
                return Some(Self::Slack);
            }
            if [
                "telegrambot",
                "twitterbot",
                "linkedinbot",
                "teamsbot",
                "signalbot",
                "redditbot",
            ]
            .iter()
            .any(|name| ua.contains(name))
            {
                return Some(Self::OpenGraph);
            }
        }
        [
            "whatsapp",
            "facebookexternalhit",
            "skypeuripreview",
            "matrix.org",
            "mattermost",
            "embedly",
            "bluesky cardyb",
        ]
        .iter()
        .any(|name| ua.contains(name))
        .then_some(Self::OpenGraph)
    }
}

pub fn preview_ttl(post: &link::Post, preview: Option<&providers::Preview>) -> u64 {
    let Some(preview) = preview else { return 15 };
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
    // A slow watch page can leave a playable oEmbed card with no counts.
    if matches!(post, link::Post::YouTube(_))
        && preview.counts.views.is_none()
        && preview.counts.likes.is_none()
    {
        return 60;
    }
    300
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
