use super::{Link, Post, handle};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum GitHub {
    Profile,
    Repository,
    File,
    Directory,
    Issue,
    Pull,
    Files,
    Commit,
    Compare,
    Release,
    Discussion,
    Gist,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Lines {
    pub first: usize,
    pub last: usize,
}

impl Lines {
    pub fn parse(anchor: &str) -> Option<Self> {
        let start = anchor.strip_prefix('L')?;
        let (first, last) = start.split_once("-L").unwrap_or((start, start));
        let line = |s: &str| match s.split_once('C') {
            Some((line, col)) => number(col).and_then(|_| number(line)),
            None => number(s),
        };
        let first = line(first)? as usize;
        let last = line(last)? as usize;
        (first <= last).then_some(Self { first, last })
    }
}

fn number(value: &str) -> Option<u32> {
    if value.starts_with('0') || !value.as_bytes().first()?.is_ascii_digit() {
        return None;
    }
    value.parse().ok()
}

fn owner(value: &str) -> bool {
    handle(value, 39, "-") && !value.starts_with('-') && !value.ends_with('-')
}

fn sha(value: &str) -> bool {
    (7..=40).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_hexdigit())
}

const PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'@');

// GitHub's file picker can encode the separators in a nested filename.
// Validate the decoded path before building either the web or raw URL.
fn path(raw: &str) -> Option<String> {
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

// HTTP clients don't send fragments. A share URL uses ?L5-L9 or
// ?issuecomment-123 so the crawler can see the same selection as the reader.
fn selection<'a>(params: &'a str, fragment: Option<&'a str>) -> Option<&'a str> {
    fragment.filter(|s| !s.is_empty()).or_else(|| {
        params.split('&').find(|s| {
            !s.contains('=')
                && (s.starts_with('L')
                    || s.starts_with("issuecomment-")
                    || s.starts_with("discussion_r")
                    || s.starts_with("pullrequestreview-")
                    || s.starts_with("diff-")
                    || s.starts_with("file-"))
        })
    })
}

pub(super) fn raw(parts: &[&str], params: &str, fragment: Option<&str>) -> Option<Link> {
    let [user, repo, tail @ ..] = parts else {
        return None;
    };
    let tail = tail.join("/");
    let file = tail
        .strip_prefix("refs/heads/")
        .or_else(|| tail.strip_prefix("refs/tags/"))
        .unwrap_or(&tail);
    link(&[user, repo, "blob", file], params, fragment, false)
}

pub(super) fn link(
    parts: &[&str],
    params: &str,
    fragment: Option<&str>,
    short: bool,
) -> Option<Link> {
    use GitHub::*;
    let [user, rest @ ..] = parts else {
        return None;
    };
    if !owner(user)
        || matches!(
            *user,
            "login" | "logout" | "settings" | "notifications" | "sessions" | "search" | "new"
        )
    {
        return None;
    }
    let mut repo = user.to_string();
    let route = if let [name, tail @ ..] = rest {
        if !handle(name, 100, "-_.") || matches!(*name, "." | "..") {
            return None;
        }
        repo.push('/');
        repo.push_str(name);
        tail
    } else {
        &[][..]
    };
    let mut share_path = format!("/gh/{repo}");
    let mut target = repo;
    let (page, long, small, suffix) = match route {
        [] if rest.is_empty() => (Profile, "", "", String::new()),
        [] => (Repository, "", "", String::new()),
        [kind @ ("blob" | "b" | "tree" | "raw"), tail @ ..] => {
            let tail = path(&tail.join("/"))?;
            match *kind {
                "tree" => (Directory, "tree", "tree", tail),
                "b" if !short => return None,
                _ if tail.contains('/') => (File, "blob", "b", tail),
                _ => return None,
            }
        }
        [
            kind @ ("issues" | "i" | "pull" | "pr" | "discussions"),
            id,
            tab @ ..,
        ] if number(id).is_some() => {
            let (page, long, small) = match (*kind, tab) {
                ("issues", []) | ("i", []) if short || *kind == "issues" => (Issue, "issues", "i"),
                ("discussions", []) => (Discussion, "discussions", "discussions"),
                ("pull" | "pr", tab) if short || *kind == "pull" => match tab {
                    [] | ["commits" | "checks"] => (Pull, "pull", "pr"),
                    ["files" | "changes"] => (Files, "pull", "pr"),
                    ["commits", hash] if sha(hash) => (Commit, "pull", "pr"),
                    _ => return None,
                },
                _ => return None,
            };
            (page, long, small, route[1..].join("/"))
        }
        ["commit", hash] | ["c", hash] if sha(hash) && (short || route[0] == "commit") => {
            (Commit, "commit", "c", hash.to_string())
        }
        ["compare", tail @ ..] => {
            let range = path(&tail.join("/"))?;
            let (base, head) = range.split_once("...")?;
            if base.is_empty() || head.is_empty() {
                return None;
            }
            (Compare, "compare", "compare", range)
        }
        ["releases", "tag", tail @ ..] => (
            Release,
            "releases/tag",
            "releases/tag",
            path(&tail.join("/"))?,
        ),
        ["releases", "latest"] => (Release, "releases", "releases", "latest".into()),
        _ => return None,
    };
    if !suffix.is_empty() {
        target.push_str(&format!("/{long}/{suffix}"));
        share_path.push_str(&format!("/{small}/{suffix}"));
    }

    let mut original = format!("https://github.com/{target}");
    let selected = selection(params, fragment);
    let lines = page == File
        && selected.is_some_and(|s| {
            s.starts_with('L') && s.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
        });
    if lines {
        Lines::parse(selected?)?;
    }
    let markdown = lines
        && suffix
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("md"));
    if markdown || (page == File && params.split('&').any(|s| s == "plain=1")) {
        original.push_str("?plain=1");
        if !markdown {
            share_path.push_str("?plain=1");
        }
    }
    if let Some(s) = selected {
        let comment = matches!(page, Issue | Pull | Files)
            && ["issuecomment-", "discussion_r", "pullrequestreview-"]
                .iter()
                .any(|prefix| {
                    s.strip_prefix(prefix).is_some_and(|id| {
                        id.as_bytes().first().is_some_and(u8::is_ascii_digit)
                            && id.parse::<u64>().is_ok_and(|n| n != 0)
                    })
                });
        let diff = matches!(page, Files | Commit | Compare)
            && s.starts_with("diff-")
            && handle(s, 100, "-");
        if comment || diff || lines {
            if comment || diff {
                target.push('#');
                target.push_str(s);
            }
            share_path.push(if share_path.contains('?') { '&' } else { '?' });
            share_path.push_str(s);
            original.push('#');
            original.push_str(s);
        } else if fragment.is_some() && handle(s, 256, "._-") {
            original.push('#');
            original.push_str(s);
            share_path.push('#');
            share_path.push_str(s);
        }
    }
    Some(Link {
        post: Post::GitHub(page, target),
        original,
        share_path,
        languages: Vec::new(),
        media_index: None,
        start_seconds: None,
    })
}

pub(super) fn gist(parts: &[&str], params: &str, fragment: Option<&str>) -> Option<Link> {
    let [user, id, rest @ ..] = parts else {
        return None;
    };
    if !owner(user) || !(5..=32).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if rest.len() > 1 || rest.first().is_some_and(|s| !sha(s)) {
        return None;
    }
    let base = parts.join("/");
    let mut original = format!("https://gist.github.com/{base}");
    let mut target = base.clone();
    let mut share_path = format!("/gist/{base}");
    if let Some(s) =
        selection(params, fragment).filter(|s| s.starts_with("file-") && handle(s, 256, "-_."))
    {
        let file = if let Some((slug, _)) = s.split_once("-L") {
            Lines::parse(&s[slug.len() + 1..])?;
            slug
        } else {
            s
        };
        target.push('#');
        target.push_str(file);
        original.push('#');
        original.push_str(s);
        share_path.push('?');
        share_path.push_str(s);
    }
    Some(Link {
        original,
        post: Post::GitHub(GitHub::Gist, target),
        share_path,
        languages: Vec::new(),
        media_index: None,
        start_seconds: None,
    })
}
