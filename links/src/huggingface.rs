use super::{Link, Post, github::Lines, handle, query, repository_path};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Hub {
    Model,
    Dataset,
    Space,
    Profile,
    Paper,
    Collection,
    Blog,
    Post,
}

impl Hub {
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Model | Self::Profile => "",
            Self::Dataset => "datasets/",
            Self::Space => "spaces/",
            Self::Paper => "papers/",
            Self::Collection => "collections/",
            Self::Blog => "blog/",
            Self::Post => "posts/",
        }
    }

    pub fn repository(self) -> bool {
        matches!(self, Self::Model | Self::Dataset | Self::Space)
    }
}

fn name(s: &str) -> bool {
    handle(s, 96, "-_.")
        && !s.starts_with(['-', '.'])
        && !s.ends_with(['-', '.'])
        && !s.contains("..")
        && !s.contains("--")
}

fn paper(id: &str) -> bool {
    id.split_once('.').is_some_and(|(month, number)| {
        month.len() == 4
            && (4..=5).contains(&number.len())
            && month
                .bytes()
                .chain(number.bytes())
                .all(|b| b.is_ascii_digit())
    })
}

pub(super) fn link(parts: &[&str], params: &str, fragment: Option<&str>) -> Option<Link> {
    let (kind, path, tail) = match parts {
        ["papers", id] if paper(id) => (Hub::Paper, id.to_string(), &[][..]),
        ["collections", owner, slug] if name(owner) && name(slug) => {
            (Hub::Collection, format!("{owner}/{slug}"), &[][..])
        }
        ["posts", user, id] if name(user) && id.parse::<u64>().is_ok() && !id.starts_with('+') => {
            (Hub::Post, format!("{user}/{id}"), &[][..])
        }
        ["blog", slug] if name(slug) => (Hub::Blog, slug.to_string(), &[][..]),
        ["blog", owner, slug] if name(owner) && name(slug) => {
            (Hub::Blog, format!("{owner}/{slug}"), &[][..])
        }
        ["datasets", owner, repo, tail @ ..] | ["spaces", owner, repo, tail @ ..]
            if name(owner) && name(repo) =>
        {
            (
                if parts[0] == "datasets" {
                    Hub::Dataset
                } else {
                    Hub::Space
                },
                format!("{owner}/{repo}"),
                tail,
            )
        }
        ["datasets", id] if name(id) => (Hub::Dataset, id.to_string(), &[][..]),
        [
            "api" | "oauth" | "login" | "logout" | "join" | "settings" | "new" | "notifications"
            | "organizations" | "orgs" | "users" | "search" | "docs" | "models" | "datasets"
            | "spaces" | "papers" | "collections" | "posts" | "blog" | "pricing" | "chat"
            | "inference" | "assets" | "tasks",
            ..,
        ] => return None,
        [user] if name(user) => (Hub::Profile, user.to_string(), &[][..]),
        [owner, repo, tail @ ..] if name(owner) && name(repo) => {
            (Hub::Model, format!("{owner}/{repo}"), tail)
        }
        _ => return None,
    };
    // A row, filename or heading changes where the reader lands. Only a
    // different revision or discussion needs its own metadata lookup.
    let mut key = path.clone();
    let mut route = format!("{}{path}", kind.prefix());
    let mut search = String::new();
    let mut file = None;
    match tail {
        [] => (),
        ["discussions"] => route.push_str("/discussions"),
        ["discussions", n] if n.parse::<u32>().is_ok_and(|n| n > 0) && !n.starts_with('+') => {
            let suffix = format!("/discussions/{n}");
            route.push_str(&suffix);
            key.push_str(&suffix);
        }
        ["viewer", rest @ ..] if kind == Hub::Dataset => {
            route.push_str("/viewer");
            if !rest.is_empty() {
                route.push('/');
                route.push_str(&repository_path(&rest.join("/"))?);
            }
            if let Some(row) = query(params, "row").and_then(|n| n.parse::<u64>().ok()) {
                search = format!("?row={row}");
            }
        }
        [
            action @ ("blob" | "raw" | "resolve" | "tree" | "commit"),
            rev,
            rest @ ..,
        ] if name(rev) => {
            if (*action == "commit"
                && (!rest.is_empty()
                    || !(7..=64).contains(&rev.len())
                    || !rev.bytes().all(|c| c.is_ascii_hexdigit())))
                || (rest.is_empty() && !matches!(*action, "tree" | "commit"))
            {
                return None;
            }
            file = match *action {
                "blob" => Some(super::FileKind::Page),
                "raw" => Some(super::FileKind::Raw),
                "resolve" => Some(super::FileKind::Download),
                _ => None,
            };
            if *rev != "main" {
                key.push_str(&format!("/tree/{rev}"));
            }
            route.push_str(&format!("/{action}/{rev}"));
            if !rest.is_empty() {
                route.push('/');
                route.push_str(&repository_path(&rest.join("/"))?);
            }
            if *action == "resolve" && query(params, "download").as_deref() == Some("true") {
                search.push_str("?download=true");
            }
        }
        _ => return None,
    }
    let mut original = format!("https://huggingface.co/{route}{search}");
    let mut share_path = format!("/hf/{route}{search}");
    // Preserve heading anchors, including when a chat app drops fragments.
    let section = query(params, "section");
    let anchor = fragment
        .or_else(|| params.split('&').find(|p| Lines::parse(p).is_some()))
        .or(section.as_deref());
    let mut lines = None;
    if let Some(anchor) = anchor.filter(|a| handle(a, 200, "_-.")) {
        original.push('#');
        original.push_str(anchor);
        share_path.push(if search.is_empty() { '?' } else { '&' });
        let range = Lines::parse(anchor);
        if range.is_none() {
            share_path.push_str("section=");
        } else if file == Some(super::FileKind::Page) {
            lines = range;
        }
        share_path.push_str(anchor);
    }
    Some(Link {
        post: Post::HuggingFace(kind, key),
        original,
        share_path,
        languages: Vec::new(),
        file,
        lines,
        media_index: None,
        start_seconds: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_links_keep_the_destination_but_drop_tracking() {
        for (source, short, target) in [
            (
                "https://hf.co/Qwen/Qwen3-8B?utm_source=twitter",
                "Qwen/Qwen3-8B",
                "Qwen/Qwen3-8B",
            ),
            (
                "http://WWW.HUGGINGFACE.CO/datasets/owner/repo/viewer/default/train?row=94&utm_id=track",
                "datasets/owner/repo/viewer/default/train?row=94",
                "datasets/owner/repo/viewer/default/train?row=94",
            ),
            (
                "/https://huggingface.co/spaces/demo/hello_world/",
                "spaces/demo/hello_world",
                "spaces/demo/hello_world",
            ),
            ("/hf.co/datasets/squad", "datasets/squad", "datasets/squad"),
            ("huggingface.co/org", "org", "org"),
            (
                "huggingface.co/org/a#model-details",
                "org/a?section=model-details",
                "org/a#model-details",
            ),
            (
                "huggingface.co/org/a/blob/dev/foo%20bar/config.json#L5-L7",
                "org/a/blob/dev/foo%20bar/config.json?L5-L7",
                "org/a/blob/dev/foo%20bar/config.json#L5-L7",
            ),
            (
                "huggingface.co/o/r/resolve/main/model.safetensors?token=drop&download=true",
                "o/r/resolve/main/model.safetensors?download=true",
                "o/r/resolve/main/model.safetensors?download=true",
            ),
            (
                "huggingface.co/o/r/discussions/45#65cb",
                "o/r/discussions/45?section=65cb",
                "o/r/discussions/45#65cb",
            ),
            (
                "huggingface.co/collections/Qwen/qwen3",
                "collections/Qwen/qwen3",
                "collections/Qwen/qwen3",
            ),
            (
                "huggingface.co/papers/1706.03762",
                "papers/1706.03762",
                "papers/1706.03762",
            ),
            ("huggingface.co/posts/u/123", "posts/u/123", "posts/u/123"),
            (
                "huggingface.co/blog/smolagents",
                "blog/smolagents",
                "blog/smolagents",
            ),
        ] {
            let link = Link::parse(source).unwrap();
            assert_eq!(link.original, format!("https://huggingface.co/{target}"));
            assert_eq!(link.share_path, format!("/hf/{short}"));
            assert!(link.languages.is_empty());
            let shared = Link::parse(&link.share_path).unwrap();
            assert_eq!(shared.original, link.original);
            assert_eq!(shared.post, link.post);
        }
        assert!(matches!(
            Link::parse("/hf/status/20").unwrap().post,
            Post::X(_)
        ));
    }

    #[test]
    fn hub_cache_identity_distinguishes_revisions_and_discussions() {
        let post = |s: &str| Link::parse(s).unwrap().post;
        let model = post("/hf/o/r");
        assert_eq!(model, post("/hf/o/r/tree/main"));
        assert_eq!(model, post("/hf/o/r/blob/main/config.json?L2"));
        assert_ne!(model, post("/hf/o/r/tree/dev"));
        assert_ne!(model, post("/hf/o/r/discussions/2"));
        assert_ne!(model, post("/hf/datasets/o/r"));
        assert_ne!(model, post("/hf/spaces/o/r"));
        assert_eq!(
            post("/hf/datasets/o/r"),
            post("/hf/datasets/o/r/viewer/train?row=1")
        );
    }

    #[test]
    fn reject_actions_impostor_hosts_and_unsafe_paths() {
        for raw in [
            "https://huggingface.co@example.com/o/r",
            "https://hf.co.evil.example/o/r",
            "https://evil.huggingface.co/o/r",
            "https://huggingface.co:8080/o/r",
            "/hf/api/models/a",
            "/hf/../a",
            "/hf/u/a/tree/../a",
            "/hf/u/a/tree/main/%2e%2e/f",
            "/hf/u/a/tree/main/b%5ct",
            "/hf/settings/tokens",
            "/hf/login",
            "/hf/datasets",
            "/hf/spaces/u",
            "/hf/papers/no",
            "/hf/o/r/discussions/zero",
            "/hf/o/r/edit/main/README.md",
            "/hf/o/r/blob/main",
            "/hf/o/r/viewer",
            "/hf/https://example.com",
            "/hf/o/r/commit/abc",
            "/hf/o/r/resolve/main/%0afile",
        ] {
            assert!(Link::parse(raw).is_none(), "{raw}");
        }
    }
}
