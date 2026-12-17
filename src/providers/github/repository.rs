use super::{Client, Details, Preview, Result, Value, http, url, web};
use futures_util::future::join3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Repository {
    pub stars: Option<u64>,
    pub forks: Option<u64>,
    pub contributors: Option<u64>,
    pub commits: Option<u64>,
    pub issues: Option<u64>,
    pub pulls: Option<u64>,
    pub releases: Option<u64>,
    pub watchers: Option<u64>,
    pub tags: Option<u64>,
    pub branch: Option<String>,
    pub license: Option<String>,
    pub readme: bool,
    pub languages: Vec<Language>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Language {
    pub name: String,
    pub tenths: u16,
    pub color: u32,
}

impl Language {
    pub fn percentage(&self) -> String {
        match self.tenths {
            0 => "<0.1%".into(),
            n if n.is_multiple_of(10) => format!("{}%", n / 10),
            n => format!("{}.{}%", n / 10, n % 10),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Metric {
    Stars,
    Forks,
    Contributors,
    Commits,
    Issues,
    Pulls,
    Watchers,
    Tags,
}

impl Metric {
    // Navigation caps these two counters at 5001, displayed as "5k+".
    pub fn capped(self, n: u64) -> bool {
        matches!(self, Self::Issues | Self::Pulls) && n == 5001
    }

    pub fn label(self, n: u64) -> &'static str {
        let plural = match self {
            Self::Stars => "Stars",
            Self::Forks => "Forks",
            Self::Contributors => "Contributors",
            Self::Commits => "Commits",
            Self::Issues => "Open issues",
            Self::Pulls => "Open PRs",
            Self::Watchers => "Watchers",
            Self::Tags => "Tags",
        };
        if n == 1 {
            plural.trim_end_matches('s')
        } else {
            plural
        }
    }
}

impl Repository {
    pub fn metrics(&self) -> impl Iterator<Item = (Metric, u64)> {
        [
            (Metric::Stars, self.stars),
            (Metric::Forks, self.forks),
            (Metric::Contributors, self.contributors),
            (Metric::Commits, self.commits),
            (Metric::Issues, self.issues),
            (Metric::Pulls, self.pulls),
            (Metric::Watchers, self.watchers),
            (Metric::Tags, self.tags.filter(|&n| n > 0)),
        ]
        .into_iter()
        .filter_map(|(key, n)| Some((key, n?)))
        .take(6)
    }

    fn supplement(&mut self, contributors: &Value, languages: &Value) {
        self.contributors = contributors["contributorCount"].as_u64();
        let Some(items) = languages["languages"].as_array() else {
            return;
        };
        // The sidebar returns rounded percentages, including an optional
        // Other slice. Never infer a distribution from just the primary language.
        if items.len() > 7 {
            return;
        }
        let mut total = 0;
        let mut parsed = Vec::new();
        for item in items {
            let Some(name) = item["name"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 60)
            else {
                return;
            };
            let Some(percent) = item["percentage"]
                .as_f64()
                .filter(|p| (0.0..=100.0).contains(p))
            else {
                return;
            };
            let tenths = (percent * 10.).round() as u16;
            let color = item["color"]
                .as_str()
                .and_then(|s| s.strip_prefix('#'))
                .filter(|s| s.len() == 6)
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .unwrap_or(0x929dbb);
            total += tenths;
            parsed.push(Language {
                name: name.into(),
                tenths,
                color,
            });
        }
        if (994..=1006).contains(&total) {
            self.languages = parsed;
        }
    }

    pub fn facts(&self) -> Vec<String> {
        let mut facts = Vec::new();
        for (key, n) in self.metrics() {
            let count = if key.capped(n) {
                "5K+".into()
            } else {
                n.to_string()
            };
            let mut label = key.label(n).to_owned();
            label[..1].make_ascii_lowercase();
            facts.push(format!("{count} {label}"));
        }
        if let Some(n) = self.releases.filter(|&n| n > 0) {
            facts.push(format!("{n} release{}", if n == 1 { "" } else { "s" }));
        }
        facts.extend(self.license.iter().cloned());
        for lang in &self.languages {
            facts.push(format!("{} {}", lang.name, lang.percentage()));
        }
        facts
    }
}

async fn sidebar(client: &Client, repo: &str, part: &str) -> Result<Value> {
    http::github_sidebar(
        client,
        url(format!("https://github.com/{repo}/_sidebar/{part}"))?,
    )
    .await
}

pub(super) async fn fetch(client: &Client, repo: &str) -> Result<Preview> {
    // The public page has separate issue and pull counters. The REST repo
    // combines them and omits the commit count. GitHub lazy-loads the two
    // small sidebar sections, so start all three reads together.
    let page = http::github_page(
        client,
        url(format!("https://github.com/{repo}"))?,
        240 * 1024,
    );
    let (page, contributors, languages) = join3(
        page,
        sidebar(client, repo, "contributors"),
        sidebar(client, repo, "languages"),
    )
    .await;
    let (mut preview, mut stats) = if let Ok(bytes) = page {
        let html = String::from_utf8_lossy(&bytes);
        if html.contains(r#"name="octolytics-dimension-repository_public" content="false""#) {
            return Err("unavailable repository");
        }
        // The About object follows the rendered README. A very long README
        // can push it outside the prefix, so load just that section instead.
        let about = match web::embedded(&html, r#""sidebarAboutData":"#)
            .or_else(|| web::embedded(&html, r#""sidebarAbout":"#))
        {
            Some(data) => data,
            None => sidebar(client, repo, "about").await.unwrap_or_default(),
        };
        parse(&html, repo, &about).ok_or("missing public repository")?
    } else {
        let data =
            http::github_json(client, url(format!("https://api.github.com/repos/{repo}"))?).await?;
        api(&data, repo).ok_or("missing public repository")?
    };
    stats.supplement(
        &contributors.unwrap_or_default(),
        &languages.unwrap_or_default(),
    );
    let details = preview
        .github
        .as_mut()
        .ok_or("missing repository metadata")?;
    if !stats.languages.is_empty() {
        details.facts.clear();
    }
    details.repository = Some(Box::new(stats));
    Ok(preview)
}

fn parse(html: &str, repo: &str, about: &Value) -> Option<(Preview, Repository)> {
    if about["repo"]["isPrivate"] == true {
        return None;
    }
    let canonical =
        web::attr(html, r#"property="og:url" content=""#)?.strip_prefix("https://github.com/")?;
    // A transfer can change both names while preserving the original link.
    let title = if canonical.split_once('/').is_some_and(|(owner, name)| {
        !owner.is_empty()
            && !name.is_empty()
            && !name.contains('/')
            && canonical
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
    }) {
        canonical
    } else {
        repo
    };
    let context = if about["repo"]["isArchived"] == true {
        "Archived repository"
    } else {
        "GitHub"
    };
    let details = Details::new(title, context);
    let text = match about["description"].as_str() {
        Some(text) => std::borrow::Cow::Borrowed(text),
        None => {
            let fallback =
                web::attr(html, r#"property="og:description" content=""#).unwrap_or_default();
            html_escape::decode_html_entities(
                fallback
                    .strip_suffix(&format!(" - {canonical}"))
                    .unwrap_or_default(),
            )
        }
    };
    let mut preview = details.finish(title, &text, &Value::Null, &Value::Null);
    preview.avatar = about["repo"]["ownerAvatarUrl"]
        .as_str()
        .and_then(|s| super::cdn_url(s, &["avatars.githubusercontent.com"]))
        .map(|s| s.replace("?s=60&", "?s=192&"));
    let nav = web::field(html, r#""localNavigation":"#).unwrap_or_default();
    let counter =
        |id: &str| nav.as_array()?.iter().find(|item| item["id"] == id)?["count"].as_u64();
    let data = html
        .split_once(r#"data-target="react-app.embeddedData">"#)
        .map_or("", |(_, s)| s);
    let commits = web::field(data, r#""commitCount":"#).and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str()?.replace(',', "").parse().ok())
    });
    let branch =
        web::field(data, r#""refInfo":"#).and_then(|v| v["name"].as_str().map(String::from));
    let licenses = data
        .split(r#""preferredFileType":"license","tabName":""#)
        .skip(1)
        .filter_map(|s| Some(s.split_once('"')?.0))
        .filter(|s| !s.is_empty() && *s != "License" && s.len() <= 32)
        .take(4)
        .collect::<Vec<_>>();
    let license = (!licenses.is_empty()).then(|| licenses.join(" · "));
    Some((
        preview,
        Repository {
            stars: about["stargazerCount"].as_u64(),
            forks: about["forksCount"].as_u64(),
            issues: counter("issues"),
            pulls: counter("pull-requests"),
            releases: about["sections"]["releases"]["releaseCount"].as_u64(),
            tags: about["sections"]["releases"]["tagCount"].as_u64(),
            watchers: about["watcherCount"].as_u64(),
            commits,
            branch,
            license,
            readme: data.contains(r#""preferredFileType":"readme""#),
            ..Default::default()
        },
    ))
}

fn api(data: &Value, repo: &str) -> Option<(Preview, Repository)> {
    if data["private"] == true {
        return None;
    }
    let context = if data["archived"] == true {
        "Archived repository"
    } else {
        "GitHub"
    };
    let mut details = Details::new(repo, context);
    if let Some(lang) = data["language"].as_str() {
        details.facts.push(lang.into());
    }
    let mut preview = details.finish(
        data["full_name"].as_str()?,
        data["description"].as_str().unwrap_or_default(),
        &data["owner"],
        &Value::Null,
    );
    preview.handle = None;
    Some((
        preview,
        Repository {
            stars: data["stargazers_count"].as_u64(),
            forks: data["forks_count"].as_u64(),
            watchers: data["subscribers_count"].as_u64(),
            branch: data["default_branch"].as_str().map(String::from),
            license: data["license"]["spdx_id"]
                .as_str()
                .filter(|s| *s != "NOASSERTION")
                .map(String::from),
            ..Default::default()
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn percentages_allow_rounding_but_require_a_whole_distribution() {
        let tiny = json!({"name":"C", "percentage":0.0, "color":"#555555"});
        let mut stats = Repository::default();
        for items in [
            json!([{"name":"Rust", "percentage":90}]),
            json!([{"name":"Rust", "percentage":100}, {"name":"C", "percentage":-1}]),
            json!([{"percentage":100}]),
        ] {
            stats.supplement(&Value::Null, &json!({"languages": items}));
            assert!(stats.languages.is_empty());
        }
        let languages = json!({"languages":[
            {"name":"Rust","percentage":99.9,"color":"#dea584"}, tiny,
        ]});
        stats.supplement(&Value::Null, &languages);
        assert_eq!(stats.languages[0].color, 0xdea584);
        assert_eq!(stats.facts(), ["Rust 99.9%", "C <0.1%"]);
    }

    #[test]
    fn disabled_tabs_have_no_count_and_private_metadata_is_rejected() {
        let html = r#"<meta property="og:url" content="https://github.com/new/project">
            <script>{"localNavigation":[{"id":"pull-requests","count":1}]}</script>
            <script data-target="react-app.embeddedData">{"payload":{"commitCount":"1,200,099","rest":"#;
        let (p, stats) = parse(
            html,
            "old/project",
            &json!({"stargazerCount":0, "watcherCount":2}),
        )
        .unwrap();
        assert_eq!(p.title, "new/project");
        assert_eq!(stats.issues, None);
        assert_eq!(
            stats.facts(),
            ["0 stars", "1200099 commits", "1 open PR", "2 watchers"]
        );
        assert!(parse(html, "old/project", &json!({"repo":{"isPrivate":true}})).is_none());
        assert!(
            api(
                &json!({"private":true,"full_name":"old/project"}),
                "old/project"
            )
            .is_none()
        );
    }
}
