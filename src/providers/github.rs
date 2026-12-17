use super::{Client, Media, Preview, Result, cdn_url, http, timestamp};
use crate::{
    link::GitHub,
    render::{compact, excerpt},
};
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

mod diff;
mod source;
mod web;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Details {
    pub repo: String,
    pub context: String,
    pub state: Option<State>,
    pub facts: Vec<String>,
    pub code: Option<Code>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<[u64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branches: Option<[String; 2]>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum State {
    Open,
    Closed,
    Merged,
    Draft,
    Completed,
}

impl State {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Closed => "Closed",
            Self::Merged => "Merged",
            Self::Draft => "Draft",
            Self::Completed => "Completed",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Code {
    Source {
        text: String,
        total: Option<usize>,
    },
    Patch {
        path: String,
        text: String,
        start: Option<[u32; 2]>,
    },
    Directory(String),
}

impl Details {
    fn new(repo: &str, context: impl Into<String>) -> Self {
        Self {
            repo: repo.into(),
            context: context.into(),
            ..Self::default()
        }
    }

    fn count(&mut self, n: &Value, unit: &str) {
        if let Some(n) = n.as_u64() {
            let suffix = if n == 1 { "" } else { "s" };
            self.facts.push(format!("{} {unit}{suffix}", compact(n)));
        }
    }

    fn changes(&mut self, v: &Value) {
        if let (Some(a), Some(d)) = (v["additions"].as_u64(), v["deletions"].as_u64()) {
            self.changes = Some([a, d]);
        }
    }

    fn finish(self, title: &str, text: &str, author: &Value, date: &Value) -> Preview {
        Preview {
            title: excerpt(title, 240, 1),
            text: excerpt(text, 1200, 16),
            handle: author["login"].as_str().map(|name| format!("@{name}")),
            avatar: author["avatar_url"]
                .as_str()
                .and_then(|url| cdn_url(url, &["avatars.githubusercontent.com"])),
            published: timestamp(date),
            github: Some(Box::new(self)),
            ..Preview::default()
        }
    }
}

fn decoded(raw: &str) -> String {
    percent_decode_str(raw).decode_utf8_lossy().into_owned()
}

fn url(raw: String) -> Result<Url> {
    Url::parse(&raw).map_err(|_| "invalid GitHub path")
}

pub(super) async fn fetch(client: &Client, kind: GitHub, path: &str) -> Result<Preview> {
    use GitHub::*;
    let (path, anchor) = path.split_once('#').map_or((path, ""), |(p, a)| (p, a));
    if kind == Profile {
        let api = url(format!("https://api.github.com/users/{path}"))?;
        return match http::github_json(client, api).await {
            Ok(data) => profile(&data).ok_or("missing profile"),
            Err("rate limited") => web::fetch(client, kind, path, "", "").await,
            Err(error) => Err(error),
        };
    }
    let (user, rest) = path.split_once('/').ok_or("missing owner")?;
    if kind == Gist {
        let api = url(format!("https://api.github.com/gists/{rest}"))?;
        return match http::github_json(client, api).await {
            Ok(data) => source::gist(&data, user, anchor).ok_or("missing public gist"),
            Err("rate limited" | "response too large") => {
                source::gist_embed(client, user, rest, anchor).await
            }
            Err(error) => Err(error),
        };
    }
    let (name, route) = rest.split_once('/').unwrap_or((rest, ""));
    let repo = &path[..user.len() + 1 + name.len()];
    let arg = route.split_once('/').map_or("", |(_, value)| value);
    let id = arg.split('/').next().unwrap_or_default();
    if kind == File {
        return source::file(client, repo, arg).await;
    }
    if kind == Discussion {
        return web::fetch(client, kind, path, repo, id).await;
    }
    let change = anchor.strip_prefix("diff-");
    if kind == Files && (anchor.is_empty() || change.is_some()) {
        return diff::unified(client, kind, repo, id, change).await;
    }
    let endpoint = if let Some(comment) = anchor.strip_prefix("issuecomment-") {
        format!("/issues/comments/{comment}")
    } else if let Some(comment) = anchor.strip_prefix("discussion_r") {
        format!("/pulls/comments/{comment}")
    } else if let Some(review) = anchor.strip_prefix("pullrequestreview-") {
        format!("/pulls/{id}/reviews/{review}")
    } else {
        match kind {
            Repository => String::new(),
            Issue => format!("/issues/{id}"),
            Pull => format!("/pulls/{id}"),
            Commit => format!(
                "/commits/{}?per_page=3",
                arg.rsplit('/').next().unwrap_or_default()
            ),
            Compare => format!("/compare/{arg}?per_page=1"),
            Release if arg == "latest" => "/releases/latest".into(),
            Release => format!("/releases/tags/{}", arg.strip_prefix("tag/").unwrap_or(arg)),
            Directory => {
                let (reference, dir) = arg.split_once('/').unwrap_or((arg, ""));
                format!("/contents/{dir}?ref={reference}")
            }
            _ => return Err("unsupported GitHub page"),
        }
    };
    let api = url(format!("https://api.github.com/repos/{repo}{endpoint}"))?;
    let data = match http::github_json(client, api).await {
        Ok(data) => data,
        Err("rate limited" | "response too large")
            if anchor.starts_with("issuecomment-")
                || (kind != Issue && anchor.starts_with("pullrequestreview-")) =>
        {
            return web::comment(client, kind, repo, id, anchor).await;
        }
        Err("rate limited" | "response too large") if kind == Compare => {
            return diff::unified(client, kind, repo, arg, change).await;
        }
        Err("rate limited" | "response too large")
            if anchor.is_empty()
                && matches!(
                    kind,
                    Repository | Issue | Pull | Release | Commit | Directory
                ) =>
        {
            return web::fetch(client, kind, path, repo, id).await;
        }
        Err(error) => return Err(error),
    };
    if !anchor.is_empty() && change.is_none() {
        return comment(&data, repo, kind, id, anchor).ok_or("missing comment");
    }
    match kind {
        Repository => repository(&data, repo),
        Issue | Pull => ticket(&data, repo, id, kind),
        Commit => commit(&data, repo, change),
        Compare => compare(
            repo,
            arg,
            &data["total_commits"],
            diff::patch(&data["files"], change),
        ),
        Directory => source::directory(&data, repo, arg),
        Release => release(&data, repo),
        _ => None,
    }
    .ok_or("missing public GitHub content")
}

fn profile(data: &Value) -> Option<Preview> {
    let login = data["login"].as_str()?;
    let mut details = Details::new("", "GitHub");
    details.count(&data["public_repos"], "public repo");
    details.count(&data["followers"], "follower");
    let title = data["name"].as_str().unwrap_or(login);
    Some(details.finish(
        title,
        data["bio"].as_str().unwrap_or_default(),
        data,
        &Value::Null,
    ))
}

fn repository(data: &Value, repo: &str) -> Option<Preview> {
    if data["private"] == true {
        return None;
    }
    let mut details = Details::new(
        repo,
        if data["archived"] == true {
            "Archived repository"
        } else {
            "GitHub"
        },
    );
    if let Some(lang) = data["language"].as_str() {
        details.facts.push(lang.into());
    }
    details.count(&data["stargazers_count"], "star");
    details.count(&data["forks_count"], "fork");
    if let Some(license) = data["license"]["spdx_id"]
        .as_str()
        .filter(|s| *s != "NOASSERTION")
    {
        details.facts.push(license.into());
    }
    let mut post = details.finish(
        data["full_name"].as_str()?,
        data["description"].as_str().unwrap_or_default(),
        &data["owner"],
        &Value::Null,
    );
    post.handle = None;
    Some(post)
}

fn body(data: &Value) -> String {
    let text = data["body_text"]
        .as_str()
        .or_else(|| data["body"].as_str())
        .unwrap_or_default();
    let mut lines = Vec::new();
    let mut comment = false;
    for line in text.lines() {
        let line = line.trim();
        if comment || line.starts_with("<!--") {
            comment = !line.contains("-->");
            continue;
        }
        let line = line
            .trim_start_matches('#')
            .strip_prefix(' ')
            .unwrap_or(line);
        if lines.is_empty()
            && (line.is_empty()
                || [
                    "summary",
                    "description",
                    "what changed",
                    "what does this pr do?",
                    "what's changed",
                    "overview",
                ]
                .iter()
                .any(|label| line.trim_end_matches(':').eq_ignore_ascii_case(label)))
        {
            continue;
        }
        if line.is_empty() && lines.last() == Some(&"") {
            continue;
        }
        lines.push(line);
        if lines.len() == 18 {
            break;
        }
    }
    lines.join("\n")
}

fn ticket(data: &Value, repo: &str, id: &str, kind: GitHub) -> Option<Preview> {
    let pr = kind == GitHub::Pull || data["pull_request"].is_object();
    let label = if pr { "Pull request" } else { "Issue" };
    let mut details = Details::new(repo, format!("{label} #{id}"));
    details.state = match data["state"].as_str() {
        _ if data["merged"] == true || data["pull_request"]["merged_at"].is_string() => {
            Some(State::Merged)
        }
        Some("closed") if data["state_reason"] == "completed" => Some(State::Completed),
        Some("closed") => Some(State::Closed),
        _ if data["draft"] == true => Some(State::Draft),
        Some("open") => Some(State::Open),
        _ => None,
    };
    if pr {
        if let (Some(base), Some(head)) =
            (data["base"]["ref"].as_str(), data["head"]["ref"].as_str())
        {
            details.branches = Some([excerpt(base, 100, 1), excerpt(head, 100, 1)]);
        }
        details.changes(data);
        details.count(&data["changed_files"], "file");
        details.count(&data["commits"], "commit");
    } else if let Some(labels) = data["labels"].as_array() {
        details.facts.extend(
            labels
                .iter()
                .take(2)
                .filter_map(|label| label["name"].as_str())
                .map(|s| excerpt(s, 36, 1)),
        );
    }
    if let Some(n) = data["comments"].as_u64() {
        let total = n.saturating_add(data["review_comments"].as_u64().unwrap_or_default());
        if total != 0 {
            details.count(&Value::from(total), "comment");
        }
    }
    let date = if data["closed_at"].is_string() {
        &data["closed_at"]
    } else {
        &data["created_at"]
    };
    Some(details.finish(data["title"].as_str()?, &body(data), &data["user"], date))
}

fn comment(data: &Value, repo: &str, kind: GitHub, id: &str, anchor: &str) -> Option<Preview> {
    // IDs are repository-wide. Never attribute a comment to an unrelated PR.
    let url = data["html_url"].as_str()?;
    let section = if kind == GitHub::Issue {
        "issues"
    } else {
        "pull"
    };
    let target = format!("https://github.com/{repo}/{section}/{id}");
    if !url.eq_ignore_ascii_case(&format!("{target}#{anchor}"))
        && !url.eq_ignore_ascii_case(&format!("{target}/files#{anchor}"))
    {
        return None;
    }
    let topic = if kind == GitHub::Issue {
        "Issue"
    } else {
        "Pull request"
    };
    let mut details = Details::new(repo, format!("{topic} #{id}"));
    let title = if let Some(path) = data["path"].as_str() {
        if let Some(hunk) = data["diff_hunk"].as_str() {
            details.code = Some(Code::Patch {
                path: String::new(),
                text: diff::review(hunk),
                start: None,
            });
        }
        match data["line"].as_u64() {
            Some(line) => format!("{path} · line {line}"),
            None => path.to_owned(),
        }
    } else if anchor.starts_with("pullrequestreview-") {
        match data["state"].as_str() {
            Some("APPROVED") => "Approved",
            Some("CHANGES_REQUESTED") => "Changes requested",
            _ => "Review",
        }
        .into()
    } else {
        "Comment".into()
    };
    let date = data.get("submitted_at").unwrap_or(&data["created_at"]);
    Some(details.finish(&title, &body(data), &data["user"], date))
}

fn commit(data: &Value, repo: &str, change: Option<&str>) -> Option<Preview> {
    let sha = data["sha"].as_str()?.get(..7)?;
    let commit = &data["commit"];
    let message = commit["message"].as_str()?;
    let mut details = Details::new(repo, format!("Commit {sha}"));
    details.changes(&data["stats"]);
    details.code = diff::patch(&data["files"], change);
    let text = if details.code.is_some() {
        ""
    } else {
        message.split_once('\n').map_or("", |(_, body)| body)
    };
    Some(details.finish(
        message.lines().next()?,
        text,
        &data["author"],
        &commit["author"]["date"],
    ))
}

fn compare(repo: &str, range: &str, count: &Value, code: Option<Code>) -> Option<Preview> {
    let mut details = Details::new(repo, "Compare");
    details.count(count, "commit");
    details.code = code;
    let (base, head) = range.split_once("...")?;
    Some(details.finish(
        &format!("{} → {}", decoded(base), decoded(head)),
        "",
        &Value::Null,
        &Value::Null,
    ))
}

fn release(data: &Value, repo: &str) -> Option<Preview> {
    if data["draft"] == true {
        return None;
    }
    let tag = data["tag_name"].as_str()?;
    let title = data["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(tag);
    let kind = if data["prerelease"] == true {
        "Pre-release"
    } else {
        "Release"
    };
    let mut details = Details::new(
        repo,
        if title == tag {
            kind.into()
        } else {
            format!("{kind} {tag}")
        },
    );
    if let Some(assets) = data["assets"].as_array().filter(|items| !items.is_empty()) {
        details.count(&Value::from(assets.len()), "asset");
    }
    Some(details.finish(title, &body(data), &data["author"], &data["published_at"]))
}
