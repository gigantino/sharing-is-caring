use super::{Link, Post, handle};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Share {
    Artifact,
    PublishedArtifact,
    Canvas,
    Chat,
    Thread,
    Site,
}

impl Share {
    pub fn site(self) -> &'static str {
        match self {
            Self::Artifact | Self::PublishedArtifact => "Claude Artifact",
            Self::Canvas => "ChatGPT Canvas",
            Self::Chat | Self::Thread => "ChatGPT",
            Self::Site => "ChatGPT Sites",
        }
    }

    pub fn url(self, id: &str) -> String {
        match self {
            Self::Artifact => format!("https://claude.ai/artifact/{id}"),
            Self::PublishedArtifact => format!("https://claude.ai/public/artifacts/{id}"),
            Self::Canvas => format!("https://chatgpt.com/canvas/shared/{id}"),
            Self::Chat => format!("https://chatgpt.com/share/{id}"),
            Self::Thread => format!("https://chatgpt.com/s/{id}"),
            Self::Site => format!("https://{id}.chatgpt.site/"),
        }
    }

    pub fn path(self, id: &str) -> String {
        let prefix = match self {
            Self::Artifact | Self::PublishedArtifact => "a",
            Self::Canvas => "canvas",
            Self::Chat | Self::Thread => "g",
            Self::Site => "site",
        };
        format!("/{prefix}/{id}")
    }

    pub(super) fn link(self, id: &str) -> Option<Link> {
        let valid = match self {
            Self::Artifact => id.len() == 22 && handle(id, 22, "-_"),
            Self::PublishedArtifact | Self::Chat => uuid(id),
            Self::Canvas => hex_id(id),
            Self::Thread => id.strip_prefix("cx_").is_some_and(hex_id),
            Self::Site => id.split_once('.').is_some_and(|(slug, account)| {
                [slug, account].iter().all(|label| {
                    handle(label, 63, "-") && !label.starts_with('-') && !label.ends_with('-')
                })
            }),
        };
        valid.then(|| Link {
            post: Post::Shared(self, id.to_owned()),
            original: self.url(id),
            share_path: self.path(id),
            languages: Vec::new(),
            file: None,
            lines: None,
            media_index: None,
            start_seconds: None,
        })
    }
}

fn hex_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}
