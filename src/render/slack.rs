use super::{Language, Media, Preview, excerpt};

pub(super) const TITLE_BYTES: usize = 180;
// Slack shows the title on one line and cuts off the rest.
const LINE_CHARS: usize = 80;

pub(super) struct PostCard {
    pub title: String,
    pub source: String,
}

// Slack's compact layout can show just the title and site name.
pub(super) fn post(
    preview: &Preview,
    site: &str,
    versions: &[(Language, &str)],
    media: &[Media],
    description: &mut String,
) -> PostCard {
    let author = excerpt(preview.handle.as_ref().unwrap_or(&preview.title), 72, 1);
    let byline = match &preview.handle {
        Some(_) => format!("{} ({author})", excerpt(&preview.title, 72, 1)),
        None => author.clone(),
    };
    let source = if preview.quote.as_ref().is_some_and(|q| q.repost) {
        format!("Reposted by {byline} · {site}")
    } else {
        format!("{byline} · {site}")
    };

    let text = versions
        .first()
        .map_or(description.as_str(), |(_, text)| text.trim());
    let title = if text.is_empty() {
        match media.first() {
            Some(m) if !m.alt.trim().is_empty() => excerpt(&m.alt, TITLE_BYTES, 1),
            Some(m) if m.video.is_some() => format!("Video by {author}"),
            Some(_) => format!("Photo by {author}"),
            None => excerpt(&preview.title, TITLE_BYTES, 1),
        }
    } else {
        let mut paragraphs = text.split("\n\n").map(str::trim).filter(|p| !p.is_empty());
        let lead = paragraphs.next().unwrap_or_default();
        let mut line = lead.replace(['\n', '\r'], " ");
        let quote_follows = preview.quote.is_some() && lead == preview.text.trim();
        if (quote_follows || lead.ends_with(':'))
            && let Some(next) = paragraphs.next()
        {
            line.push_str(if quote_follows { " — " } else { " " });
            line.push_str(&next.replace(['\n', '\r'], " "));
        }
        excerpt(&line, TITLE_BYTES, 1)
    };
    // Repeat the text below when the end of the title is hidden.
    let visible = title.chars().count() <= LINE_CHARS;
    if visible && title == *description {
        description.clear();
    } else if visible
        && description
            .strip_prefix(&title)
            .is_some_and(|rest| rest.starts_with("\n\n"))
    {
        description.drain(..title.len() + 2);
    }
    PostCard { title, source }
}
