use super::{GitHub, Link, Preview, Snippet, State, canvas::*, selection};
use crate::{
    link::Post,
    providers::github::{Code, Details},
};

mod editor;
mod repository;
mod summary;

const PAD: i32 = 52;
const HEADER: i32 = 178;
const FOOTER: i32 = 95;

// Discord sizes one gallery image to 600 × 350 but crops it to the
// container's inner width (566 px). Taller cards already fit. Only the
// background, rules and line highlights should run into the cropped area.
const fn right_edge(height: i32) -> i32 {
    let visible = 566 * height / 350;
    let narrowest = WIDTH * 566 / 600;
    if visible < narrowest {
        narrowest - PAD
    } else if visible < WIDTH {
        visible - PAD
    } else {
        WIDTH - PAD
    }
}

pub(super) fn theme(kind: GitHub, details: &Details, title: &str) -> u32 {
    let filename = match &details.code {
        Some(Code::Patch { path, .. }) if matches!(kind, GitHub::Commit | GitHub::Compare) => path
            .split_once(" · ")
            .map_or(path.as_str(), |(name, _)| name),
        _ => title,
    };
    match details.state {
        Some(State::Open) => 0x4bdd9b,
        Some(State::Draft) => 0xa2b4d2,
        Some(State::Closed) => 0xff7081,
        Some(State::Completed | State::Merged) => 0xb390ff,
        None if kind == GitHub::Repository => repository::accent(details),
        None if kind == GitHub::Release => 0xffc674,
        None => match filename.rsplit('.').next().unwrap_or("") {
            "blood" | "rb" => 0xff607e,
            "rs" | "swift" | "html" => 0xff9f6b,
            "js" | "jsx" | "mjs" | "py" => 0xf6d16d,
            "go" | "c" => 0x5ed6e7,
            "sh" | "bash" => 0x6ddb9e,
            "css" | "cs" => 0xb394ff,
            _ => 0x6caaff,
        },
    }
}

// Prefer native chat text to a bitmap with missing glyphs. Do this before
// advertising a card URL, without laying out or rasterising the image.
pub(super) fn available(
    kind: GitHub,
    post: &Preview,
    details: &Details,
    snippet: &Snippet,
) -> bool {
    let label = sans(32, WHITE);
    if kind == GitHub::Repository {
        return label.supports(&post.title)
            && details.repository.as_deref().is_some_and(|r| {
                r.metrics().next().is_some() && r.languages.iter().all(|l| label.supports(&l.name))
            });
    }
    post.media.is_empty()
        && label.supports(&post.title)
        && label.supports(&details.context)
        && details.facts.iter().all(|s| label.supports(s))
        && post.handle.as_ref().is_none_or(|s| label.supports(s))
        && details
            .branches
            .as_ref()
            .is_none_or(|b| b.iter().all(|s| mono(29, WHITE).supports(s)))
        && match &details.code {
            Some(Code::Source { .. } | Code::Patch { .. }) => {
                !snippet.text.trim().is_empty()
                    && mono(26, WHITE).supports(&snippet.text)
                    && label.supports(&snippet.location)
            }
            Some(Code::Directory(names)) => !names.is_empty() && mono(32, WHITE).supports(names),
            None => {
                !matches!(kind, GitHub::File | GitHub::Directory | GitHub::Gist)
                    && (kind != GitHub::Profile || label.supports(&post.text))
            }
        }
}

pub fn draw(link: &Link, post: &Preview) -> Option<Vec<u8>> {
    let Post::GitHub(kind, ref path) = link.post else {
        return None;
    };
    let details = post.github.as_deref()?;
    let selected = selection(&link.original);
    let snippet = super::snippet(link, post, details);
    if !available(kind, post, details, &snippet) {
        return None;
    }
    let anchor = path.split_once('#').map_or("", |(_, anchor)| anchor);
    let canvas = match &details.code {
        _ if let Some(stats) = details.repository.as_deref() => {
            repository::draw(post, details, stats)
        }
        Some(Code::Source { .. } | Code::Patch { .. }) => {
            editor::draw(kind, post, details, &snippet, selected.is_some(), anchor)?
        }
        _ => summary::draw(kind, post, details, anchor),
    };
    canvas.png()
}

fn repo(canvas: &mut Canvas, name: &str, y: i32, room: i32) -> i32 {
    canvas.icon(PAD, y, 44, WHITE, Icon::Github);
    let label = sans(32, LIGHT);
    let name = label.fit(name, room - 64, true);
    let mut x = PAD + 64;
    if let Some((owner, project)) = name.split_once('/') {
        x = canvas.text(x, y, label, owner);
        x = canvas.text(x, y, sans(32, DIM), " / ");
        canvas.text(x, y, sans(32, WHITE), project)
    } else {
        canvas.text(x, y, label, &name)
    }
}

fn file_header(
    canvas: &mut Canvas,
    details: &Details,
    filename: &str,
    patch: bool,
    snippet: Option<&Snippet>,
) {
    let inner = right_edge(canvas.height) - PAD;
    canvas.glow(740, HEADER);
    let label = sans(32, GREY);
    let context = label.fit(&details.context, 540, false);
    let mut x = repo(
        canvas,
        &details.repo,
        54,
        inner - label.width(&context) - 96,
    );
    canvas.rect(x + 28, 38, 2, 32, RULE);
    x += 56;
    let icon = if patch {
        Icon::Diff
    } else if details.context == "Gist" {
        Icon::Code
    } else {
        Icon::Branch
    };
    canvas.icon(x, 54, 30, GREY, icon);
    x = canvas.text(x + 42, 54, label, &context);
    let name = sans(48, WHITE);
    let filename = if name.width(filename) <= inner {
        filename.to_owned()
    } else {
        let leaf = filename.rsplit('/').next().unwrap_or(filename);
        let mut path = leaf;
        while let Some((parent, _)) = filename[..filename.len() - path.len()]
            .trim_end_matches('/')
            .rsplit_once('/')
        {
            let tail = &filename[parent.len() + 1..];
            if name.width(tail) + name.width("…/") > inner {
                break;
            }
            path = tail;
        }
        name.fit(&format!("…/{path}"), inner, true)
    };
    let mut start = PAD;
    let mut file = filename.as_str();
    if let Some((dir, leaf)) = filename.rsplit_once('/')
        && !leaf.is_empty()
    {
        start = canvas.text(start, 123, sans(48, GREY), dir);
        start = canvas.text(start, 123, sans(48, DIM), "/");
        file = leaf;
    }
    let right = canvas.text(start, 123, name, file);
    let room = right_edge(canvas.height) - right.max(x);
    if let (Some(Code::Source { text, .. }), Some(snippet)) = (&details.code, snippet) {
        editor::minimap(canvas, room, text, snippet);
    }
    canvas.rect(0, HEADER - 2, WIDTH, 2, RULE);
}

fn changes(c: &mut Canvas, x: i32, y: i32, [add, del]: [u64; 2]) -> i32 {
    let x = c.text(x, y, mono(31, GREEN), &format!("+{add}"));
    let x = c.text(x + 22, y, mono(31, RED), &format!("−{del}"));
    let width = 186;
    let start = x + 36;
    match (add, del) {
        (0, 0) => c.round(start, y - 7, width, 14, 7, RULE),
        (0, _) => c.round(start, y - 7, width, 14, 7, RED),
        (_, 0) => c.round(start, y - 7, width, 14, 7, GREEN),
        _ => {
            let ratio = add as f64 / (add as f64 + del as f64);
            let split = (ratio * (width - 6) as f64).round() as i32;
            let split = split.clamp(8, width - 14);
            c.round(start, y - 7, split, 14, 7, GREEN);
            c.round(start + split + 6, y - 7, width - split - 6, 14, 7, RED);
        }
    }
    start + width
}
