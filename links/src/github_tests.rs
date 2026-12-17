use crate::{GitHub, Link, Post, github::Lines};

#[test]
fn github_routes_round_trip_without_tracking() {
    for (url, short, original) in [
        (
            "github.com/anomalyco/thorn/blob/dev/cli%2Fui.blood?utm_content=x#L5-L8",
            "/gh/anomalyco/thorn/b/dev/cli/ui.blood?L5-L8",
            "github.com/anomalyco/thorn/blob/dev/cli/ui.blood#L5-L8",
        ),
        (
            "raw.githubusercontent.com/anomalyco/thorn/refs/heads/dev/cli/ui.blood#L5",
            "/gh/anomalyco/thorn/b/dev/cli/ui.blood?L5",
            "github.com/anomalyco/thorn/blob/dev/cli/ui.blood#L5",
        ),
        (
            "github.com/owner/project/blob/main/src/app/routes/a/b/c/[id]/index.ts",
            "/gh/owner/project/b/main/src/app/routes/a/b/c/%5Bid%5D/index.ts",
            "github.com/owner/project/blob/main/src/app/routes/a/b/c/%5Bid%5D/index.ts",
        ),
        (
            "github.com/o/r/blob/v1.2/日本の (案).md?utm_source=xyz#L11-L19",
            "/gh/o/r/b/v1.2/%E6%97%A5%E6%9C%AC%E3%81%AE%20%28%E6%A1%88%29.md?L11-L19",
            "github.com/o/r/blob/v1.2/%E6%97%A5%E6%9C%AC%E3%81%AE%20%28%E6%A1%88%29.md?plain=1#L11-L19",
        ),
        (
            "github.com/o/r/pull/42?utm_source=discard",
            "/gh/o/r/pr/42",
            "github.com/o/r/pull/42",
        ),
        (
            "github.com/o/r/pull/42/files#discussion_r456",
            "/gh/o/r/pr/42/files?discussion_r456",
            "github.com/o/r/pull/42/files#discussion_r456",
        ),
        (
            "github.com/o/r/issues/3#issuecomment-4567890123",
            "/gh/o/r/i/3?issuecomment-4567890123",
            "github.com/o/r/issues/3#issuecomment-4567890123",
        ),
        (
            "github.com/o/r/pull/7/commits/abcdef0123",
            "/gh/o/r/pr/7/commits/abcdef0123",
            "github.com/o/r/pull/7/commits/abcdef0123",
        ),
        (
            "github.com/o/r/commit/1234567",
            "/gh/o/r/c/1234567",
            "github.com/o/r/commit/1234567",
        ),
        (
            "github.com/o/r/tree/main/src/ui",
            "/gh/o/r/tree/main/src/ui",
            "github.com/o/r/tree/main/src/ui",
        ),
        (
            "github.com/o/r/releases/tag/v1.5.0",
            "/gh/o/r/releases/tag/v1.5.0",
            "github.com/o/r/releases/tag/v1.5.0",
        ),
        (
            "github.com/o/r/compare/a...b",
            "/gh/o/r/compare/a...b",
            "github.com/o/r/compare/a...b",
        ),
        (
            "github.com/o/r/discussions/20",
            "/gh/o/r/discussions/20",
            "github.com/o/r/discussions/20",
        ),
        (
            "github.com/o/r#installation",
            "/gh/o/r#installation",
            "github.com/o/r#installation",
        ),
        ("github.com/octocat", "/gh/octocat", "github.com/octocat"),
        (
            "gist.github.com/octocat/123abcd#file-test-rs-L4-L8",
            "/gist/octocat/123abcd?file-test-rs-L4-L8",
            "gist.github.com/octocat/123abcd#file-test-rs-L4-L8",
        ),
    ] {
        for input in [
            url.to_string(),
            format!("https://{url}"),
            format!("/{url}"),
            format!("/https://{url}"),
            short.to_owned(),
        ] {
            let link = Link::parse(&input).unwrap_or_else(|| panic!("{input}"));
            assert_eq!(link.share_path, short, "{input}");
            assert_eq!(link.original, format!("https://{original}"), "{input}");
            assert_eq!(link.post, Link::parse(short).unwrap().post);
            assert!(link.languages.is_empty());
        }
    }
}

#[test]
fn line_selections_share_a_source_but_keep_their_own_link() {
    let a = Link::parse("/github.com/o/r/blob/dev/file_name.rs?L5-L8").unwrap();
    let b = Link::parse("/gh/o/r/b/dev/file_name.rs?L45-L68").unwrap();
    assert_eq!(a.post, b.post);
    assert_eq!(
        a.post,
        Post::GitHub(GitHub::File, "o/r/blob/dev/file_name.rs".into())
    );
    assert_ne!(a.original, b.original);
    assert_eq!(Lines::parse("L5-L8"), Some(Lines { first: 5, last: 8 }));
    for selection in [
        "L0",
        "L1-L0",
        "L42-L4",
        "L12-",
        "L+4",
        "L4294967296",
        "L23-L10000000000",
    ] {
        assert!(Lines::parse(selection).is_none());
    }
}

#[test]
fn reject_invalid_github_routes() {
    for url in [
        "github.com.evil.example/o/r",
        "github.com@other.example/o/r",
        "github.com/o/..",
        "github.com/o/r/blob/dev/a/../file",
        "github.com/o/r/blob/dev/%2e%2e%2fa",
        "github.com/o/r/blob/dev/test%5Cfile",
        "github.com/o/r/blob/dev//a",
        "github.com/o/r/blob/dev/%0D%0Aextra",
        "github.com/o/r/blob/main",
        "github.com/o/r/blob/dev/a#L0",
        "github.com/o/r/issues/0",
        "github.com/o/r/pull/2/settings",
        "github.com/o/r/pull/1/../../2",
        "github.com/o/r/commit/bad-id",
        "github.com/o/r/actions/secrets",
        "github.com/login",
        "github.com/settings/profile",
        "gist.github.com/u/abc/123",
        "github.com/o/r/compare/a",
        "github.com/o/r/tree/../x",
        "raw.githubusercontent.com/o/r/%2Fpath/file",
        "/gh/o/r/b/main/a%00b",
    ] {
        assert!(Link::parse(url).is_none(), "{url}");
    }
}

#[test]
fn github_comments_and_diffs_keep_their_own_targets() {
    for (url, anchor) in [
        ("o/r/pr/42", "pullrequestreview-487687169"),
        (
            "o/r/pr/42/files",
            "diff-4795b2bc8a2ac82f7c16985975dffe52bb4435555755f321f9ab7d76f5b48807R1408",
        ),
        ("o/r/pr/42/files", "discussion_r162030040"),
        ("o/r/i/10", "issuecomment-5202404297"),
    ] {
        let page = format!("/gh/{url}");
        let original = Link::parse(&page).unwrap();
        let link = Link::parse(&format!("{}#{anchor}", original.original)).unwrap();
        assert_ne!(original.post, link.post);
        assert_eq!(link.share_path, format!("{page}?{anchor}"));
        assert_eq!(
            Link::parse(&link.share_path).unwrap().original,
            link.original
        );
    }
    let file = Link::parse("/gist/user/abcdef?file-main-c-L4").unwrap();
    let part = Link::parse("/gist/user/abcdef?file-main-c-L1-L5").unwrap();
    assert_eq!(file.post, part.post);
    assert_eq!(
        Lines::parse("L4C12-L6C7"),
        Some(Lines { first: 4, last: 6 })
    );
}
