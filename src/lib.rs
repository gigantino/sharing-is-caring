pub use sharing_links as link;
pub use sharing_links::LINK_LIMIT;
pub mod providers;
pub mod render;

#[cfg(target_arch = "wasm32")]
mod edge;

#[derive(spelter_worker::WorkerBindings)]
pub struct Settings {
    pub fxtwitter_counts: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Crawler {
    Discord,
    OpenGraph,
}

impl Crawler {
    pub fn from_user_agent(user_agent: &str) -> Option<Self> {
        let ua = user_agent.to_ascii_lowercase();
        if ua.contains("discordbot") {
            return Some(Self::Discord);
        }
        [
            "telegrambot",
            "slackbot",
            "whatsapp",
            "facebookexternalhit",
            "twitterbot",
            "linkedinbot",
            "skypeuripreview",
            "teamsbot",
            "signalbot",
            "redditbot",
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
