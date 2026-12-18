use super::{Client, Details, GitHub, Preview, Result, Value, http, ticket, url};
use crate::providers::html;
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
        GitHub::Issue | GitHub::Directory => (path.to_owned(), 192),
        GitHub::Profile => (path.to_owned(), 144),
        GitHub::Commit => (path.to_owned(), 208),
        _ => (path.to_owned(), 64),
    };
    let data = http::github_page(
        client,
        url(format!("https://github.com/{page}"))?,
        limit * 1024,
    )
    .await?;
    let html = String::from_utf8_lossy(&data);
    if html.contains(r#"name="octolytics-dimension-repository_public" content="false""#) {
        return Err("unavailable repository");
    }
    if kind == GitHub::Profile {
        return profile(&html, path).ok_or("missing profile");
    }
    if kind == GitHub::Directory {
        let arg = path.split_once("/tree/").ok_or("missing directory")?.1;
        let tree = embedded(&html, r#""tree":"#).ok_or("missing tree")?;
        return super::source::directory(&tree, repo, arg).ok_or("missing directory");
    }
    parse(&html, kind, repo, id).ok_or("no public GitHub metadata")
}

fn profile(html: &str, login: &str) -> Option<Preview> {
    let profile =
        attr(html, r#"property="og:url" content=""#)?.strip_prefix("https://github.com/")?;
    if !profile.eq_ignore_ascii_case(login) {
        return None;
    }
    let field = |key| {
        html.split_once(key)?
            .1
            .split_once('<')
            .map(|(v, _)| v.trim())
    };
    let name = field(r#"itemprop="name">"#)
        .filter(|s| !s.is_empty())
        .unwrap_or(profile);
    let bio = attr(html, r#"data-bio-text=""#).unwrap_or_default();
    let repos = attr(html, r#"property="og:description" content=""#).and_then(|s| {
        s.strip_prefix(profile)?
            .strip_prefix(" has ")?
            .split_whitespace()
            .next()?
            .replace(',', "")
            .parse::<u64>()
            .ok()
    });
    let mut details = Details::new("", "GitHub");
    details.count(&json!(repos), "public repo");
    if let Some((_, rest)) = html.split_once(&format!(
        r#"href="https://github.com/{profile}?tab=followers">"#
    )) && let Some((link, _)) = rest.split_once("</a>")
        && let Some((_, count)) = link.split_once(r#"<span class="text-bold color-fg-default">"#)
        && let Some((count, _)) = count.split_once("</span>")
        && !count.is_empty()
        && count.len() < 12
        && count
            .bytes()
            .all(|b| b.is_ascii_digit() || b".,kmKM".contains(&b))
    {
        details.facts.push(format!(
            "{} {}",
            count.to_ascii_uppercase(),
            if count == "1" {
                "follower"
            } else {
                "followers"
            }
        ));
    }
    Some(details.finish(
        &html_escape::decode_html_entities(name),
        &html_escape::decode_html_entities(bio),
        &json!({"login":profile}),
        &Value::Null,
    ))
}

pub(super) fn attr<'a>(html: &'a str, marker: &str) -> Option<&'a str> {
    Some(html.split_once(marker)?.1.split_once('"')?.0)
}

pub(super) fn embedded(html: &str, key: &str) -> Option<Value> {
    let data = html
        .split_once(r#"data-target="react-app.embeddedData">"#)?
        .1;
    field(data, key)
}

pub(super) fn field(data: &str, key: &str) -> Option<Value> {
    let value = data.split_once(key)?.1;
    // Read the one object we use. The rest of the page may be incomplete.
    serde_json::Deserializer::from_str(value)
        .into_iter()
        .next()?
        .ok()
}

fn parse(html: &str, kind: GitHub, repo: &str, id: &str) -> Option<Preview> {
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
    let name = if kind == GitHub::Discussion {
        // GitHub appends the project and discussion number after the title.
        let project = repo.strip_prefix("orgs/").unwrap_or(repo);
        title
            .strip_suffix(&format!(" · {project} · Discussion #{id}"))
            .unwrap_or(&title)
    } else if kind == GitHub::Issue {
        title
            .strip_suffix(&format!(" · Issue #{id} · {repo}"))
            .unwrap_or(&title)
    } else {
        title
            .rsplit_once(" · ")
            .map_or(title.as_ref(), |(name, _)| name)
    };
    if kind == GitHub::Release {
        let title = name.strip_prefix("Release ").unwrap_or(name);
        return Some(details.finish(title, text, &Value::Null, &Value::Null));
    }
    if kind == GitHub::Commit
        && let Some(commit) = embedded(html, r#""commitRoute":{"commit":"#)
    {
        details.context = format!("Commit {}", commit["oid"].as_str()?.get(..7)?);
        if let Some(stats) = embedded(html, r#""headerInfo":"#) {
            details.changes(&stats);
        }
        // The abbreviated page can end in the middle of a large diff. Use
        // just the first complete file, or keep the commit summary alone.
        if let Some(first) = embedded(html, r#""diffEntryData":["#)
            && let Some(path) = first["path"].as_str()
            && let Some(lines) = first["diffLines"].as_array()
        {
            let patch = lines
                .iter()
                .filter_map(|line| line["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            details.code = super::diff::named_hunk(path, &patch, "");
        }
        let author = &commit["authors"][0];
        let user = json!({"login":author["login"],"avatar_url":author["avatarUrl"]});
        return Some(details.finish(name, text, &user, &commit["authoredDate"]));
    }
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
    let tags = html::div(html, anchor, 16 * 1024)?;
    if !tags.first()?.has_class("js-targetable-element") {
        return None;
    }
    let with_class = |class: &str| {
        tags[1..]
            .iter()
            .position(|tag| tag.has_class(class))
            .map(|i| i + 1)
    };
    let author = &tags[with_class("author")?];
    let name = author.attr("href")?.strip_prefix('/')?;
    if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return None;
    }
    let permalink = with_class("js-timestamp")?;
    if tags[permalink].attr("href")?.strip_prefix('#')? != anchor {
        return None;
    }
    let date = tags
        .iter()
        .find(|tag| tag.parent == Some(permalink))?
        .attr("datetime")?;
    let state = if anchor.starts_with("pullrequestreview-") {
        let header = tags[author.parent?].parent.unwrap_or(0);
        html::text(&tags, header).find_map(|word| match word.trim() {
            "approved these changes" => Some("APPROVED"),
            "requested changes" => Some("CHANGES_REQUESTED"),
            _ => None,
        })
    } else {
        None
    };
    let text = with_class("js-comment-body").map(|i| html::text(&tags, i).collect::<String>());
    if text.is_none() && state.is_none() {
        return None;
    }
    Some(json!({
        "html_url":target,"body_text":text,"created_at":date,"state":state,
        "user":{"login":name,"avatar_url":format!("https://avatars.githubusercontent.com/{name}?size=96")}
    }))
}

#[test]
fn pull_comment_stays_inside_the_verified_review() {
    let page = r#"
        1 < 2 <br / ><svg><title/></svg>
        <div data-id="pullrequestreview-3" class="js-targetable-element"></div>
        <DIV CLASS='other js-targetable-element' ID='pullrequestreview-3'>
          <header><strong><a href='/Ada-B' class='author'>Ada</a></strong> requested changes
            <a HREF='#pullrequestreview-3' class='js-timestamp'>
              <relative-time datetime='2026-01-02'></relative-time>
            </a>
          </header>
          <div class='js-comment-body'>One <div>two <b>&amp; three</b></div><br>four</div>
        </DIV>
        <div class='js-comment-body'>Other</div>"#;
    let parse = |html: &str| pull_comment(html, "target", "pullrequestreview-3");
    let review = parse(page).unwrap();
    assert_eq!(review["user"]["login"], "Ada-B");
    assert_eq!(review["state"], "CHANGES_REQUESTED");
    assert_eq!(review["created_at"], "2026-01-02");
    assert_eq!(review["body_text"], "One two & threefour");
    for (from, to) in [
        ("other js-targetable-element", "not-js-targetable-element"),
        ("#pullrequestreview-3", "#pullrequestreview-33"),
        ("/Ada-B", "/Ada/B"),
        ("<relative-time", "<span></span><relative-time"),
        ("datetime", "data-datetime"),
    ] {
        assert!(parse(&page.replace(from, to)).is_none(), "{from}");
    }
    let direct = page
        .replace("<header><strong>", "")
        .replace("</strong>", "")
        .replace("</header>", "");
    assert_eq!(parse(&direct).unwrap()["state"], "CHANGES_REQUESTED");
    let missing = page
        .replace("requested changes", "")
        .replacen("js-comment-body", "hidden", 1);
    assert!(parse(&missing).is_none());
}
