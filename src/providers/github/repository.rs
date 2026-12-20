use super::{Client, Details, Media, Preview, Result, Value, http, url, web};
use crate::providers::{array, first_json};
use futures_util::future::join3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Repository {
    pub partial: bool,
    pub stars: Option<u64>,
    pub forks: Option<u64>,
    pub contributors: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub avatar_ids: Vec<u64>,
    pub authors: Option<u64>,
    pub commits: Option<u64>,
    pub issues: Option<u64>,
    pub pulls: Option<u64>,
    pub releases: Option<u64>,
    pub watchers: Option<u64>,
    pub tags: Option<u64>,
    pub branch: Option<String>,
    pub license: Option<String>,
    pub readme: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub readme_sections: Vec<(String, String)>,
    pub has_commits: bool,
    pub has_issues: bool,
    pub has_pulls: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_color: Option<u32>,
    pub languages: Vec<Language>,
}

#[derive(Debug, Hash, Serialize, Deserialize)]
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

    fn fallback_color(name: &str, index: usize) -> u32 {
        match name {
            "Rust" => 0xdea584,
            "JavaScript" => 0xf1e05a,
            "TypeScript" => 0x3178c6,
            "Python" => 0x3572a5,
            "Go" => 0x00add8,
            "C" => 0x555555,
            "C++" => 0xf34b7d,
            "C#" => 0x7355dd,
            "Java" => 0xb07219,
            "Shell" => 0x89e051,
            "HTML" => 0xe34c26,
            "CSS" => 0x663399,
            "Ruby" => 0x701516,
            "PHP" => 0x4f5d95,
            "Swift" => 0xf05138,
            "Kotlin" => 0xa97bff,
            "Lua" => 0x000080,
            "Zig" => 0xec915c,
            "Objective-C" => 0x438eff,
            "Dart" => 0x00b4ab,
            "Vue" => 0x41b883,
            "Svelte" => 0xff3e00,
            "Scala" => 0xc22d40,
            "Haskell" => 0x5e5086,
            "Jupyter Notebook" => 0xda5b0b,
            "Nix" => 0x7e7eff,
            "R" => 0x198ce7,
            "PowerShell" => 0x012456,
            "Elixir" => 0x8847b9,
            "SCSS" => 0xc6538c,
            "JSON" => 0x292929,
            "TOML" => 0x9c4221,
            "YAML" => 0xcb171e,
            "Markdown" => 0x083fa1,
            "XML" => 0x0060ac,
            "Dockerfile" => 0x384d54,
            "F#" => 0xb845fc,
            "Perl" => 0x0298c3,
            "CoffeeScript" => 0x244776,
            "CMake" => 0xda3434,
            "WebAssembly" => 0x04133b,
            "GraphQL" => 0xe10098,
            "Julia" => 0xa270ba,
            "OCaml" => 0xef7a08,
            "Astro" => 0xff5a03,
            "Clojure" => 0xdb5855,
            "GDScript" => 0x355570,
            "Other" => 0xededed,
            _ => [
                0x64dbc8, 0x9282fc, 0xe8a95a, 0xe16e8a, 0x6da6e8, 0x96bf60, 0xababc7,
            ][index],
        }
    }

    // The REST endpoint provides bytes rather than the sidebar's swatches.
    fn from_bytes(data: &Value) -> Option<Vec<Self>> {
        let mut bytes = data
            .as_object()?
            .iter()
            .map(|(name, n)| {
                let size = n.as_u64()?;
                (!name.is_empty() && name.len() <= 60 && size > 0).then_some((name.as_str(), size))
            })
            .collect::<Option<Vec<_>>>()?;
        let total = bytes
            .iter()
            .try_fold(0u64, |sum, (_, n)| sum.checked_add(*n))?;
        bytes.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        if bytes.len() > 7 {
            let other = bytes.drain(6..).map(|(_, n)| n).sum();
            bytes.push(("Other", other));
        }
        Some(
            bytes
                .into_iter()
                .enumerate()
                .map(|(i, (name, n))| Language {
                    name: name.into(),
                    color: Self::fallback_color(name, i),
                    tenths: (n as f64 / total as f64 * 1000.).round() as u16,
                })
                .collect(),
        )
    }
}

#[derive(Clone, Copy, Hash)]
pub enum Metric {
    Stars,
    Forks,
    Contributors,
    Authors,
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
            Self::Authors => "Authors",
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
    pub fn primary_language(&self) -> Option<&Language> {
        self.languages
            .iter()
            .filter(|lang| lang.name != "Other")
            .min_by_key(|lang| std::cmp::Reverse(lang.tenths))
    }

    pub fn metrics(&self) -> impl Iterator<Item = (Metric, u64)> {
        [
            (Metric::Stars, self.stars),
            (Metric::Forks, self.forks),
            (Metric::Contributors, self.contributors),
            (Metric::Authors, self.authors),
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
        for person in array(&contributors["contributors"]).take(3) {
            if let Some(id) = person["avatarUrl"].as_str().and_then(avatar_id)
                && !self.avatar_ids.contains(&id)
            {
                self.avatar_ids.push(id);
            }
        }
        if let Some(parsed) = Self::parse_languages(&languages["languages"]) {
            self.languages = parsed;
        }
    }

    fn parse_languages(value: &Value) -> Option<Vec<Language>> {
        let items = value.as_array()?;
        // The sidebar returns rounded percentages, including an optional
        // Other slice. Never infer a distribution from just the primary language.
        if items.len() > 7 {
            return None;
        }
        let mut total = 0;
        let mut parsed = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let name = item["name"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 60)?;
            let percent = item["percentage"]
                .as_f64()
                .filter(|p| (0.0..=100.0).contains(p))?;
            let tenths = (percent * 10.).round() as u16;
            let color = item["color"]
                .as_str()
                .and_then(|s| s.strip_prefix('#'))
                .filter(|s| s.len() == 6)
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .unwrap_or_else(|| Language::fallback_color(name, i));
            total += tenths;
            parsed.push((
                percent,
                Language {
                    name: name.into(),
                    tenths,
                    color,
                },
            ));
        }
        if !(994..=1006).contains(&total) {
            return None;
        }
        parsed.sort_by(|(a, x), (b, y)| {
            (x.name == "Other")
                .cmp(&(y.name == "Other"))
                .then_with(|| b.total_cmp(a))
        });
        Some(parsed.into_iter().map(|(_, lang)| lang).collect())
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
            if matches!(key, Metric::Authors) {
                label.push_str(" (including anonymous)");
            }
            facts.push(format!("{count} {label}"));
        }
        if let Some(n) = self.releases.filter(|&n| n > 0) {
            facts.push(format!("{n} release{}", if n == 1 { "" } else { "s" }));
        }
        facts.extend(self.license.iter().cloned());
        for lang in &self.languages {
            facts.push(format!("{} {}", lang.name, lang.percentage()));
        }
        if let Some(branch) = &self.branch {
            facts.push(format!("default branch {branch}"));
        }
        facts
    }
}

pub(crate) fn avatar_id(url: &str) -> Option<u64> {
    let path = url.strip_prefix("https://avatars.githubusercontent.com/u/")?;
    let id = path.split('?').next()?;
    if !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    id.parse().ok().filter(|n| *n > 0)
}

pub const AVATAR_SIZE: usize = 84;

#[derive(Default)]
pub struct Avatars {
    pub owner: Option<Vec<u8>>,
    pub contributors: Vec<Vec<u8>>,
}

fn portrait_ids(owner: Option<u64>, contributors: &[u64]) -> impl Iterator<Item = u64> + '_ {
    owner.into_iter().chain(
        contributors
            .iter()
            .take(3)
            .copied()
            .filter(move |id| Some(*id) != owner),
    )
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn portrait_requests(post: &Preview) -> usize {
    let Some(repo) = post
        .github
        .as_ref()
        .and_then(|details| details.repository.as_ref())
    else {
        return 0;
    };
    portrait_ids(crate::render::cover_owner(post), &repo.avatar_ids).count()
}

pub async fn avatars(client: &Client, post: &Preview) -> Avatars {
    let Some(Details {
        repo: path,
        repository: Some(repo),
        ..
    }) = post.github.as_deref()
    else {
        return Avatars::default();
    };
    let owner = crate::render::cover_owner(post);
    let mut ids = repo.avatar_ids.clone();
    #[cfg(target_arch = "wasm32")]
    let recover = usize::from(client.remaining()) >= 2 + usize::from(owner.is_some());
    #[cfg(not(target_arch = "wasm32"))]
    let recover = true;
    if ids.is_empty()
        && repo.authors.is_some_and(|n| n > 0)
        && recover
        && let Ok(src) = url(format!(
            "https://api.github.com/repos/{path}/contributors?per_page=3"
        ))
        && let Ok(people) = http::github_sidebar(client, src).await
    {
        ids.extend(
            array(&people)
                .take(3)
                .filter_map(|p| avatar_id(p["avatar_url"].as_str()?)),
        );
    }
    let requests = portrait_ids(owner, &ids);
    let photos = futures_util::future::join_all(requests.map(|id| async move {
        let src = url(format!(
            "https://avatars.githubusercontent.com/u/{id}?s={AVATAR_SIZE}&v=4"
        ))
        .ok()?;
        Some((id, http::avatar(client, src).await.ok()?))
    }))
    .await;
    let mut photos = photos
        .into_iter()
        .flatten()
        .collect::<std::collections::HashMap<_, _>>();
    Avatars {
        owner: owner.and_then(|id| photos.get(&id).cloned()),
        contributors: ids
            .into_iter()
            .take(3)
            .filter_map(|id| photos.remove(&id))
            .collect(),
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
    let html = String::from_utf8_lossy(page.as_deref().unwrap_or_default());
    if html.contains(r#"name="octolytics-dimension-repository_public" content="false""#) {
        return Err("unavailable repository");
    }
    let canonical = web::attr(&html, r#"property="og:url" content=""#)
        .and_then(|s| s.strip_prefix("https://github.com/"));
    let (mut preview, mut stats, sections, fallback) = if let Some(canonical) = canonical {
        // The About object follows the rendered README. A very long README
        // can push it outside the prefix, so load just that section instead.
        let about = match web::embedded(&html, r#""sidebarAboutData":"#)
            .or_else(|| web::embedded(&html, r#""sidebarAbout":"#))
        {
            Some(data) => data,
            None => sidebar(client, repo, "about").await.unwrap_or_default(),
        };
        let (preview, stats) =
            parse(&html, repo, canonical, &about).ok_or("missing public repository")?;
        (preview, stats, about["sections"].clone(), None)
    } else {
        let endpoint = url(format!("https://api.github.com/repos/{repo}"))?;
        match http::github_json(client, endpoint).await {
            Ok(data) => {
                let (preview, stats) = api(&data, repo).ok_or("missing public repository")?;
                (preview, stats, Value::Null, Some(data))
            }
            Err("rate limited" | "server error" | "request failed" | "invalid JSON") => {
                let about = sidebar(client, repo, "about").await?;
                if !public_about(&about, repo) {
                    return Err("missing public repository");
                }
                let (preview, stats) =
                    parse("", repo, repo, &about).ok_or("missing public repository")?;
                (preview, stats, Value::Null, None)
            }
            Err(error) => return Err(error),
        }
    };
    stats.supplement(
        &contributors.unwrap_or_default(),
        &languages.unwrap_or_default(),
    );
    let languages = sections["languages"] == true
        || fallback.as_ref().is_some_and(|d| d["language"].is_string());
    let contributors = sections["contributors"] == true || fallback.is_some();
    let result = stats
        .recover(client, repo, languages, contributors, fallback.as_ref())
        .await;
    stats.partial = canonical.is_none() || result.is_err() || stats.stars.is_none();
    let details = preview
        .github
        .as_mut()
        .ok_or("missing repository metadata")?;
    if !stats.languages.is_empty() {
        stats.primary_color = None;
        details.facts.clear();
    }
    details.repository = Some(Box::new(stats));
    Ok(preview)
}

impl Repository {
    async fn recover(
        &mut self,
        client: &Client,
        repo: &str,
        languages: bool,
        contributors: bool,
        api: Option<&Value>,
    ) -> Result<()> {
        let endpoint = |part| url(format!("https://api.github.com/repos/{repo}/{part}"));
        if languages && self.languages.is_empty() {
            let data = http::github_sidebar(client, endpoint("languages")?).await?;
            self.languages = Language::from_bytes(&data).ok_or("invalid language sizes")?;
        }
        if let Some(data) = api {
            if let Some(total) = data["open_issues_count"].as_u64()
                && total > 0
                && data["has_pull_requests"] != false
            {
                let prs = http::github_count(client, endpoint("pulls")?).await?;
                self.pulls = Some(prs);
                // REST combines open issues and PRs. Never display that
                // combined counter as an issue count by itself.
                if self.has_issues {
                    self.issues = total.checked_sub(prs);
                }
            }
            self.commits = Some(http::github_count(client, endpoint("commits")?).await?);
        }
        if contributors && self.contributors.is_none() {
            // GitHub only associates the first 500 author email addresses
            // with accounts here. Include anonymous records and label them
            // separately from the contributor count shown on the repo page.
            self.authors =
                Some(http::github_count(client, endpoint("contributors?anon=1")?).await?);
        }
        Ok(())
    }
}

fn public_about(about: &Value, repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    about["repo"]["isPrivate"] == false
        && about["repo"]["visibilityLabel"] == "Public"
        && about["ownerLogin"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(owner))
        && about["repoName"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(name))
}

fn artwork(html: &str, title: &str) -> Option<Media> {
    let image = web::attr(html, r#"property="og:image" content=""#)?;
    let (id, file) = image
        .strip_prefix("https://repository-images.githubusercontent.com/")?
        .split_once('/')?;
    let expected = web::attr(
        html,
        r#"name="octolytics-dimension-repository_id" content=""#,
    );
    if !(1..=20).contains(&id.len())
        || !id.bytes().all(|b| b.is_ascii_digit())
        || expected.is_some_and(|expected| id != expected)
        || !(1..=256).contains(&file.len())
        || !file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return None;
    }
    let mut media = Media::new(image, &["repository-images.githubusercontent.com"])?;
    let alt = web::attr(html, r#"property="og:image:alt" content=""#)
        .filter(|s| !s.is_empty())
        .unwrap_or(title);
    media.alt = crate::render::excerpt(&html_escape::decode_html_entities(alt), 900, 4);
    Some(media)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OverviewFile {
    preferred_file_type: Option<String>,
    repo_name: Option<String>,
    header_info: Option<Value>,
}

fn readme_sections(data: &str, name: &str) -> Vec<(String, String)> {
    let Some((_, files)) = data.split_once(r#""overviewFiles":"#) else {
        return Vec::new();
    };
    if !files.contains(r#""headerInfo":"#) {
        return Vec::new();
    }
    let Some(info) = first_json::<Vec<OverviewFile>>(files).and_then(|files| {
        files
            .into_iter()
            .find(|file| {
                file.preferred_file_type.as_deref() == Some("readme")
                    && file
                        .repo_name
                        .as_ref()
                        .is_none_or(|s| s.eq_ignore_ascii_case(name))
            })?
            .header_info
    }) else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    for entry in array(&info["toc"]).take(100) {
        let (Some(level @ (2 | 3)), Some(text), Some(anchor)) = (
            entry["level"].as_u64(),
            entry["text"].as_str(),
            entry["anchor"].as_str(),
        ) else {
            continue;
        };
        let text = text.trim();
        if !(2..=26).contains(&text.chars().count())
            || !text.chars().any(char::is_alphanumeric)
            || !text
                .chars()
                .all(|c| c.is_alphanumeric() || " -'’+?&".contains(c))
            || !(1..=64).contains(&anchor.len())
            || !anchor
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        {
            continue;
        }
        let lower = text.to_ascii_lowercase();
        if lower.eq_ignore_ascii_case(name)
            || lower.starts_with("license ")
            || matches!(
                lower.as_str(),
                "readme"
                    | "contents"
                    | "table of contents"
                    | "license"
                    | "licence"
                    | "credits"
                    | "contribute"
                    | "contributing"
                    | "contributors"
                    | "acknowledgments"
                    | "acknowledgements"
                    | "about"
            )
        {
            continue;
        }
        let preferred = [
            "getting started",
            "quickstart",
            "quick start",
            "try",
            "install",
            "download",
            "usage",
            "how to use",
            "demo",
            "docs",
            "documentation",
            "example",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix));
        candidates.push((level, !preferred, text, anchor));
    }
    candidates.sort_by_key(|&(level, priority, ..)| (level, priority));
    let mut result: Vec<(String, String)> = Vec::new();
    let mut remaining = 45;
    for (_, _, text, anchor) in candidates {
        let width = text.chars().count();
        if width <= remaining
            && !result
                .iter()
                .any(|(t, a)| t.eq_ignore_ascii_case(text) || a.eq_ignore_ascii_case(anchor))
        {
            result.push((text.into(), anchor.into()));
            remaining -= width;
            if result.len() == 3 {
                break;
            }
        }
    }
    result
}

fn parse(html: &str, repo: &str, canonical: &str, about: &Value) -> Option<(Preview, Repository)> {
    if about["repo"]["isPrivate"] == true {
        return None;
    }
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
            if fallback
                == format!(
                    "Contribute to {canonical} development by creating an account on GitHub."
                )
            {
                std::borrow::Cow::Borrowed("")
            } else {
                html_escape::decode_html_entities(
                    fallback
                        .strip_suffix(&format!(" - {canonical}"))
                        .unwrap_or(fallback),
                )
            }
        }
    };
    let mut preview = details.finish(title, &text, &Value::Null, &Value::Null);
    if let Some(media) = artwork(html, title) {
        preview.media.push(media);
    }
    preview.avatar = about["repo"]["ownerAvatarUrl"]
        .as_str()
        .and_then(|s| super::cdn_url(s, &["avatars.githubusercontent.com"]))
        .map(|s| s.replace("?s=60&", "?s=192&"))
        .or_else(|| {
            let id = about["repo"]["ownerId"].as_u64().filter(|id| *id > 0)?;
            Some(format!(
                "https://avatars.githubusercontent.com/u/{id}?s=192&v=4"
            ))
        });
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
    let license = (!licenses.is_empty())
        .then(|| licenses.join(" · "))
        .or_else(|| {
            about["repo"]["license"]["spdxId"]
                .as_str()
                .filter(|s| !s.is_empty() && *s != "NOASSERTION" && s.len() <= 32)
                .map(String::from)
        });
    let readme_sections = readme_sections(data, title.rsplit('/').next().unwrap_or(title));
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
            readme: !readme_sections.is_empty() || data.contains(r#""preferredFileType":"readme""#),
            readme_sections,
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
    let has_issues = data["has_issues"] == true;
    let has_pulls = data["has_pull_requests"] == true;
    let empty = data["open_issues_count"].as_u64() == Some(0);
    Some((
        preview,
        Repository {
            primary_color: data["language"]
                .as_str()
                .filter(|name| !name.is_empty())
                .map(|name| Language::fallback_color(name, 0)),
            stars: data["stargazers_count"].as_u64(),
            forks: data["forks_count"].as_u64(),
            watchers: data["subscribers_count"].as_u64(),
            has_commits: data["pushed_at"].is_string()
                && data["size"].as_u64().is_some_and(|s| s > 0),
            has_issues,
            has_pulls,
            issues: (empty && has_issues).then_some(0),
            pulls: (empty && has_pulls).then_some(0),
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
    fn readme_sections_prefer_useful_chapters_from_the_matching_readme() {
        let files = json!([
            {"preferredFileType":"license","headerInfo":{"toc":[{"level":2,"text":"Terms","anchor":"terms"}]}},
            {"preferredFileType":"readme","repoName":"othertool","headerInfo":{"toc":[{"level":2,"text":"Another","anchor":"another"}]}},
            {"preferredFileType":"readme","repoName":"HYVEL","headerInfo":{"toc":[
                {"level":1,"text":"Hyvel","anchor":"hyvel"},
                {"level":2,"text":"Features","anchor":"features"},
                {"level":3,"text":"Quick start","anchor":"quick-start"},
                {"level":2,"text":"Try it","anchor":"try-it"},
                {"level":2,"text":"TRY IT","anchor":"try-it-1"},
                {"level":2,"text":"Getting started","anchor":"try-it"},
                {"level":2,"text":"Install the public alpha","anchor":"install-the-public-alpha"},
                {"level":2,"text":"Ways to build this from source","anchor":"source"},
                {"level":2,"text":"Credits","anchor":"credits"}
            ]}},
        ]);
        let html = format!(
            r#"<script data-target="react-app.embeddedData">{{"overviewFiles":{files}}}</script>"#
        );
        let (_, stats) = parse(&html, "o/hyvel", "o/hyvel", &Value::Null).unwrap();
        assert!(stats.readme);
        assert_eq!(
            stats.readme_sections,
            [
                ("Try it".into(), "try-it".into()),
                (
                    "Install the public alpha".into(),
                    "install-the-public-alpha".into()
                ),
                ("Features".into(), "features".into()),
            ]
        );
    }

    #[test]
    fn readme_sections_skip_unsafe_links_and_respect_the_label_budget() {
        let toc = json!([
            {"level":2,"text":"@everyone","anchor":"everyone"},
            {"level":2,"text":"[Bad](link)","anchor":"bad"},
            {"level":2,"text":"Next","anchor":"next) [test](https://other"},
            {"level":2,"text":"Usage","anchor":"usage#extra"},
            {"level":2,"text":"Table of contents","anchor":"contents"},
            {"level":2,"text":"Download & Requirements","anchor":"download--requirements"},
            {"level":2,"text":"Getting started today!","anchor":"getting-started-today"},
            {"level":2,"text":"How to use this keyboard","anchor":"usage"},
            {"level":3,"text":"Examples","anchor":"examples_1"}
        ]);
        let data =
            json!({"overviewFiles":[{"preferredFileType":"readme","headerInfo":{"toc":toc}}]});
        assert_eq!(
            readme_sections(&data.to_string(), "r"),
            [
                (
                    "Download & Requirements".into(),
                    "download--requirements".into()
                ),
                ("Examples".into(), "examples_1".into())
            ]
        );
    }

    #[test]
    fn truncated_readme_retains_link_and_license_without_borrowing_a_toc() {
        let about = json!({"repo":{"license":{"spdxId":"MIT"}}});
        let html = r#"<script data-target="react-app.embeddedData">{"overviewFiles":[{"preferredFileType":"readme","richText":"truncated"#;
        let (_, stats) = parse(html, "o/r", "o/r", &about).unwrap();
        assert!(stats.readme && stats.readme_sections.is_empty());
        assert_eq!(stats.license.as_deref(), Some("MIT"));
        let html = r#"<script data-target="react-app.embeddedData">{"overviewFiles":[{"preferredFileType":"readme"},{"preferredFileType":"license","tabName":"Apache-2.0","headerInfo":{"toc":[{"level":2,"text":"Terms","anchor":"terms"}]}}]}</script>"#;
        let (_, stats) = parse(html, "o/r", "o/r", &about).unwrap();
        assert!(stats.readme && stats.readme_sections.is_empty());
        assert_eq!(stats.license.as_deref(), Some("Apache-2.0"));
        let about = json!({"repo":{"license":{"spdxId":"NOASSERTION"}}});
        assert!(parse("", "o/r", "o/r", &about).unwrap().1.license.is_none());
    }

    #[test]
    fn primary_language_ignores_other_and_uses_unrounded_shares() {
        let mut repo = Repository::default();
        repo.supplement(
            &Value::Null,
            &json!({"languages":[
                {"name":"Other","percentage":50},
                {"name":"Kotlin","percentage":24.99,"color":null},
                {"name":"Rust","percentage":25.01,"color":"#aBCdEf"}
            ]}),
        );
        let primary = repo.primary_language().unwrap();
        assert_eq!(primary.name, "Rust");
        assert_eq!(primary.color, 0xabcdef);
        assert_eq!(repo.languages[1].color, 0xa97bff);
        assert_eq!(repo.languages[2].name, "Other");
        repo.supplement(
            &Value::Null,
            &json!({"languages":[{"name":"Other","percentage":100}]}),
        );
        assert!(repo.primary_language().is_none());
        repo.languages = Language::from_bytes(&json!({"Rust":5001,"Java":4999})).unwrap();
        assert_eq!(repo.primary_language().unwrap().color, 0xdea584);
    }

    #[test]
    fn only_use_artwork_uploaded_for_this_repository() {
        let art = |url: &str| {
            let html = format!(
                r#"<meta property="og:image" content="{url}">
                <meta name="octolytics-dimension-repository_id" content="42">"#
            );
            artwork(&html, "o/r")
        };
        let url = "https://repository-images.githubusercontent.com/42/ab-cd";
        assert_eq!(art(url).unwrap().alt, "o/r");
        for invalid in [
            "https://repository-images.githubusercontent.com.example.org/42/ab-cd",
            "https://repository-images.githubusercontent.com/99/ab-cd",
            "https://repository-images.githubusercontent.com/42/../ab-cd",
            "https://opengraph.githubassets.com/hash/o/r",
            "http://repository-images.githubusercontent.com/42/ab-cd",
        ] {
            assert!(art(invalid).is_none());
        }
    }

    #[test]
    fn artwork_and_description_survive_missing_sidebar_data() {
        let html = r#"<meta property="og:image" content="https://repository-images.githubusercontent.com/42/ab-cd">
            <meta property="og:description" content="Tools for Rust &amp; Python - o/r">"#;
        let (post, _) = parse(html, "o/r", "o/r", &Value::Null).unwrap();
        assert_eq!(post.text, "Tools for Rust & Python");
        assert_eq!(post.media[0].alt, "o/r");
    }

    #[test]
    fn empty_descriptions_skip_github_signup_text() {
        let html = r#"<meta property="og:description" content="Contribute to o/r development by creating an account on GitHub.">"#;
        let (post, _) = parse(html, "o/r", "o/r", &Value::Null).unwrap();
        assert!(post.text.is_empty());
    }

    #[test]
    fn cover_owner_is_prioritized_and_counted_only_once() {
        assert_eq!(
            portrait_ids(Some(9), &[1, 2, 9]).collect::<Vec<_>>(),
            [9, 1, 2]
        );
        assert_eq!(
            portrait_ids(Some(9), &[1, 2, 3, 4]).collect::<Vec<_>>(),
            [9, 1, 2, 3]
        );
    }

    #[test]
    fn portraits_require_public_account_ids() {
        assert_eq!(
            avatar_id("https://avatars.githubusercontent.com/u/42?s=64&v=4"),
            Some(42)
        );
        for invalid in [
            "https://example.org/u/42",
            "https://avatars.githubusercontent.com/u/42/more",
            "https://avatars.githubusercontent.com/u/0",
            "https://avatars.githubusercontent.com/u/+42",
        ] {
            assert_eq!(avatar_id(invalid), None);
        }
    }

    #[test]
    fn language_byte_totals_use_the_whole_repo_and_keep_the_largest_entries() {
        let languages = Language::from_bytes(&json!({
            "C": 34, "Rust": 50, "JavaScript": 5, "HTML": 3,
            "CSS": 2, "TypeScript": 4, "Python": 1, "Shell": 1
        }))
        .unwrap();
        assert_eq!(languages.len(), 7);
        assert_eq!(languages[0].name, "Rust");
        assert_eq!(languages[0].percentage(), "50%");
        assert_eq!(languages[6].name, "Other");
        assert_eq!(languages[6].percentage(), "2%");
        assert!(Language::from_bytes(&json!({"C": 0})).is_none());
        assert!(Language::from_bytes(&json!({"C": u64::MAX, "Ruby": 1})).is_none());
    }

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
    fn zero_open_items_needs_no_pagination_and_respects_disabled_tabs() {
        let (_, stats) = api(
            &json!({
                "full_name":"a/b","open_issues_count":0,"has_issues":true,"has_pull_requests":false
            }),
            "a/b",
        )
        .unwrap();
        assert_eq!(stats.facts(), ["0 open issues"]);
        assert!(!stats.has_pulls);
        assert!(!stats.has_commits);
    }

    #[test]
    fn disabled_tabs_have_no_count_and_private_metadata_is_rejected() {
        let html = r#"<meta property="og:url" content="https://github.com/new/project">
            <script>{"localNavigation":[{"id":"pull-requests","count":1}]}</script>
            <script data-target="react-app.embeddedData">{"payload":{"commitCount":"1,200,099","rest":"#;
        let (p, stats) = parse(
            html,
            "old/project",
            "new/project",
            &json!({"stargazerCount":0, "watcherCount":2}),
        )
        .unwrap();
        assert_eq!(p.title, "new/project");
        assert_eq!(stats.issues, None);
        assert_eq!(
            stats.facts(),
            ["0 stars", "1200099 commits", "1 open PR", "2 watchers"]
        );
        assert!(
            parse(
                html,
                "old/project",
                "new/project",
                &json!({"repo":{"isPrivate":true}})
            )
            .is_none()
        );
        assert!(
            api(
                &json!({"private":true,"full_name":"old/project"}),
                "old/project"
            )
            .is_none()
        );
    }
}
