use super::{Client, Details, GitHub, Preview, Result, Value, http, ticket, url};
use serde_json::json;

// Anonymous API limits are shared with other traffic from the same edge.
// Keep a single bounded page read as a fallback. Discussions use this directly.
pub(super) async fn fetch(
    client: &Client,
    kind: GitHub,
    path: &str,
    repo: &str,
    id: &str,
) -> Result<Preview> {
    let (page, limit) = match kind {
        GitHub::Pull => (format!("{repo}/pull/{id}/files"), 160),
        GitHub::Issue | GitHub::Repository => (path.to_owned(), 192),
        _ => (path.to_owned(), 64),
    };
    let data = http::prefix(
        client,
        url(format!("https://github.com/{page}"))?,
        limit * 1024,
    )
    .await?;
    parse(&String::from_utf8_lossy(&data), kind, repo, id).ok_or("no public GitHub metadata")
}

fn attr<'a>(html: &'a str, marker: &str) -> Option<&'a str> {
    Some(html.split_once(marker)?.1.split_once('"')?.0)
}

fn embedded(html: &str, key: &str) -> Option<Value> {
    let data = html
        .split_once(r#"data-target="react-app.embeddedData">"#)?
        .1;
    let value = data.split_once(key)?.1;
    // Read the one object we use. The rest of the page may be incomplete.
    serde_json::Deserializer::from_str(value)
        .into_iter()
        .next()?
        .ok()
}

fn parse(html: &str, kind: GitHub, repo: &str, id: &str) -> Option<Preview> {
    if html.contains(r#"name="octolytics-dimension-repository_public" content="false""#) {
        return None;
    }
    let title = attr(html, r#"property="og:title" content=""#)?;
    let title = html_escape::decode_html_entities(title);
    let text = attr(html, r#"property="og:description" content=""#).unwrap_or_default();
    let text = html_escape::decode_html_entities(text);
    let text = text.strip_suffix(&format!(" - {repo}")).unwrap_or(&text);
    if kind == GitHub::Pull {
        return pull(html, repo, id, &title, text);
    }
    if kind == GitHub::Issue
        && let Some(issue) = embedded(html, r#""issue":"#)
        && issue["number"].as_u64() == id.parse().ok()
        && issue["title"].is_string()
    {
        let data = json!({
            "title":issue["title"], "body":issue["body"], "comments":issue["totalCommentsCount"],
            "state":issue["state"].as_str()?.to_ascii_lowercase(),
            "state_reason":issue["stateReason"].as_str().map(str::to_ascii_lowercase),
            "user":{"login":issue["author"]["login"],"avatar_url":issue["author"]["avatarUrl"]},
            "created_at":issue["createdAt"], "closed_at":issue["closedAt"]
        });
        return ticket(&data, repo, id, kind);
    }
    let context = match kind {
        GitHub::Issue => format!("Issue #{id}"),
        GitHub::Discussion => format!("Discussion #{id}"),
        GitHub::Release => "Release".into(),
        GitHub::Commit => "Commit".into(),
        _ => "GitHub".into(),
    };
    let mut details = Details::new(repo, context);
    let name = if kind == GitHub::Repository {
        if let Some(about) = embedded(html, r#""sidebarAbout":"#) {
            details.count(&about["stargazerCount"], "star");
            details.count(&about["forksCount"], "fork");
        }
        repo
    } else {
        title.split(" · ").next().unwrap_or(&title)
    };
    Some(details.finish(name, text, &Value::Null, &Value::Null))
}

// The public Files tab carries both the pull request metadata and the
// diffstat, including for large PRs where the patch itself is truncated.
fn pull(html: &str, repo: &str, id: &str, title: &str, text: &str) -> Option<Preview> {
    let title = title
        .rsplit_once(" · Pull Request #")
        .map_or(title, |(t, _)| t);
    let (title, user) = match title.rsplit_once(" by ") {
        Some((t, login))
            if !login.is_empty()
                && login
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-') =>
        {
            (
                t,
                json!({"login":login, "avatar_url":format!("https://avatars.githubusercontent.com/{login}?size=96")}),
            )
        }
        _ => (title, Value::Null),
    };
    let state = attr(html, r#"title="Status: "#);
    let stats = html
        .split_once(r#"id="diffstat""#)
        .map_or("", |(_, tail)| tail);
    let delta = |marker: &str| {
        let number = stats.split_once(marker)?.1.split_once('<')?.0.trim();
        number
            .trim_start_matches(['+', '−', '-'])
            .replace(',', "")
            .parse::<u64>()
            .ok()
    };
    let count = |marker: &str| attr(html, marker)?.replace(',', "").parse::<u64>().ok();
    let mut branches = html
        .split(r#"" class="commit-ref "#)
        .take(2)
        .filter_map(|s| {
            let value = s.rsplit_once(r#"<span title=""#)?.1;
            let (_, branch) = value.split_once(':')?;
            (!branch.contains(['<', '"'])).then(|| html_escape::decode_html_entities(branch))
        });
    // GitHub escapes the Markdown-derived description a second time.
    let data = json!({
        "title":title, "body_text":html_escape::decode_html_entities(text), "user":user,
        "state":state.map(str::to_ascii_lowercase), "merged":state==Some("Merged"), "draft":state==Some("Draft"),
        "additions":delta(r#"class="color-fg-success">"#), "deletions":delta(r#"class="color-fg-danger">"#),
        "changed_files":count(r#"id="files_tab_counter" title=""#), "comments":count(r#"id="conversation_tab_counter" title=""#),
        "commits":count(r#"id="commits_tab_counter" title=""#),
        "base":{"ref":branches.next()}, "head":{"ref":branches.next()},
        "created_at":attr(html, r#"<relative-time datetime=""#),
    });
    ticket(&data, repo, id, GitHub::Pull)
}

// The API sometimes runs out of anonymous requests on just one edge. Read
// only the exact reply or review, never the first comment on the page.
pub(super) async fn comment(
    client: &Client,
    kind: GitHub,
    repo: &str,
    id: &str,
    anchor: &str,
) -> Result<Preview> {
    let section = if kind == GitHub::Issue {
        "issues"
    } else {
        "pull"
    };
    let base = format!("https://github.com/{repo}/{section}/{id}");
    let target = format!("{base}#{anchor}");
    let raw = http::prefix(client, url(base)?, 256 * 1024).await?;
    let html = String::from_utf8_lossy(&raw);
    if html.contains(r#"name="octolytics-dimension-repository_public" content="false""#) {
        return Err("unavailable repository");
    }
    let data = if kind == GitHub::Issue {
        issue_comment(&html, &target)
    } else {
        pull_comment(&html, &target, anchor)
    }
    .ok_or("missing comment")?;
    super::comment(&data, repo, kind, id, anchor).ok_or("wrong comment")
}

fn issue_comment(html: &str, target: &str) -> Option<Value> {
    let timeline = embedded(html, r#""timelineItems":"#)?;
    let node = timeline["edges"]
        .as_array()?
        .iter()
        .map(|edge| &edge["node"])
        .find(|node| {
            node["url"]
                .as_str()
                .is_some_and(|url| url.eq_ignore_ascii_case(target))
        })?;
    if node["isMinimized"] == true {
        return None;
    }
    Some(json!({
        "html_url":node["url"], "body":node["body"].as_str()?, "created_at":node["createdAt"],
        "user":{"login":node["author"]["login"].as_str()?, "avatar_url":node["author"]["avatarUrl"]}
    }))
}

fn pull_comment(html: &str, target: &str, anchor: &str) -> Option<Value> {
    let at = html.find(&format!(r#"id="{anchor}""#))?;
    let block = &html[html[..at].rfind("<div")?..];
    let fragment = scraper::Html::parse_fragment(&block[..block.floor_char_boundary(16 * 1024)]);
    let root = fragment.root_element().child_elements().next()?;
    if root.attr("id")? != anchor || !root.value().classes().any(|c| c == "js-targetable-element") {
        return None;
    }
    let with_class = |class: &str| {
        root.descendent_elements()
            .find(|node| node.value().classes().any(|c| c == class))
    };
    let author = with_class("author")?;
    let name = author.attr("href")?.strip_prefix('/')?;
    if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return None;
    }
    let permalink = with_class("js-timestamp")?;
    if permalink.attr("href")?.strip_prefix('#')? != anchor {
        return None;
    }
    let date = permalink.child_elements().next()?.attr("datetime")?;
    let state = if anchor.starts_with("pullrequestreview-") {
        let header = scraper::ElementRef::wrap(author.parent()?.parent()?)?;
        let mut words = header.text().map(str::trim);
        words.find_map(|word| match word {
            "approved these changes" => Some("APPROVED"),
            "requested changes" => Some("CHANGES_REQUESTED"),
            _ => None,
        })
    } else {
        None
    };
    let text = with_class("js-comment-body").map(|node| node.text().collect::<String>());
    if text.is_none() && state.is_none() {
        return None;
    }
    Some(json!({
        "html_url":target,"body_text":text,"created_at":date,"state":state,
        "user":{"login":name,"avatar_url":format!("https://avatars.githubusercontent.com/{name}?size=96")}
    }))
}
