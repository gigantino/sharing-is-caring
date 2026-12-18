//! Public Hub metadata only. Never fetch model weights, dataset rows, or the
//! running app behind a Space, even for a link to a specific file or row.
use super::{Client, Media, Preview, Result, cdn_url, http, timestamp};
use crate::{
    link::{Hub, Link, Post},
    render::{compact, exact, excerpt},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

#[derive(Clone, Copy, Debug, Hash, Serialize, Deserialize)]
pub enum Kind {
    Model,
    Dataset,
    Space,
    Profile,
    Organization,
    Paper,
    Collection,
    Discussion,
    PullRequest,
}

#[derive(Debug, Hash, Serialize, Deserialize)]
pub struct Details {
    pub kind: Kind,
    pub owner: String,
    pub facts: Vec<String>,
    pub stats: Vec<(String, String)>,
    pub base_model: Option<String>,
}

impl Details {
    fn new(kind: Kind, owner: &str) -> Self {
        Self {
            kind,
            owner: excerpt(owner, 200, 1),
            facts: vec![],
            stats: vec![],
            base_model: None,
        }
    }

    fn fact(&mut self, value: &str) {
        if !value.trim().is_empty() {
            self.facts.push(excerpt(value, 120, 1));
        }
    }

    fn stat(&mut self, label: &str, value: &str) {
        self.stats.push((label.into(), excerpt(value, 40, 1)));
    }

    fn number(&mut self, label: &str, value: &Value) {
        if let Some(n) = value.as_u64() {
            let count = if n < 10_000 { exact(n) } else { compact(n) };
            self.stat(label, &count);
        }
    }

    fn preview(self, title: &str, text: &str) -> Option<Preview> {
        (!title.trim().is_empty()).then(|| Preview {
            title: excerpt(title, 320, 1),
            text: excerpt(text, 800, 8),
            hub: Some(Box::new(self)),
            ..Preview::default()
        })
    }
}

fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

fn label(raw: &str) -> String {
    let mut name = raw.replace(['-', '_'], " ");
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    name
}

fn license(id: &str) -> String {
    match id {
        "apache-2.0" => "Apache 2.0".into(),
        "mit" | "isc" | "odc-by" | "unlicense" => id.to_ascii_uppercase(),
        "" | "other" | "unknown" => String::new(),
        _ if id.starts_with("cc-") => id.rsplit_once('-').map_or_else(
            || id.into(),
            |(name, version)| {
                format!(
                    "{} {version}",
                    name.to_ascii_uppercase().replacen('-', " ", 1)
                )
            },
        ),
        _ if id.starts_with("llama") => format!("Llama {}", &id[5..]),
        _ => id.into(),
    }
}

fn public(data: &Value) -> bool {
    data["private"] == false
        && data["disabled"] != true
        && matches!(data["visibility"].as_str(), None | Some("public"))
}

fn repository(kind: Hub, data: &Value) -> Option<Preview> {
    if !public(data) {
        return None;
    }
    let id = string(&data["id"]);
    let (owner, name) = id.split_once('/')?;
    let tags = || {
        data["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
    };
    let tag = |key: &str| tags().find_map(|s| s.strip_prefix(key)).unwrap_or_default();
    let mut title = name;
    let mut text = "";
    let mut card = match kind {
        Hub::Model => {
            let mut card = Details::new(Kind::Model, owner);
            card.fact(&label(string(&data["pipeline_tag"])));
            let library = string(&data["library_name"]);
            card.fact(match library {
                "sentence-transformers" => "Sentence Transformers",
                "transformers" => "Transformers",
                "diffusers" => "Diffusers",
                "timm" => "timm",
                other => other,
            });
            let tensors = &data["safetensors"];
            if data["gguf"].is_object() || tags().any(|s| s == "gguf") {
                card.fact("GGUF");
            } else if tensors.is_object() || tags().any(|s| s == "safetensors") {
                card.fact("Safetensors");
                if let Some(types) = tensors["parameters"].as_object()
                    && types.len() == 1
                    && let Some(dtype) = types.keys().next()
                {
                    card.fact(dtype);
                }
            }
            let params = if tensors["total"].is_u64() {
                &tensors["total"]
            } else {
                &data["gguf"]["total"]
            };
            if params != 0 {
                card.number("Parameters", params);
            }
            let base = tag("base_model:");
            if base != id
                && base.matches('/').count() == 1
                && let Some(link) = Link::parse(&format!("/hf/{base}"))
                && let Post::HuggingFace(Hub::Model, path) = link.post
                && path == base
            {
                card.base_model = Some(path);
            }
            card
        }
        Hub::Dataset => {
            let mut card = Details::new(Kind::Dataset, owner);
            card.fact(&label(tag("task_categories:")));
            card.fact(&label(tag("format:")));
            if tags().filter(|s| s.starts_with("language:")).count() == 1 {
                let language = tag("language:");
                card.fact(&if language == "en" {
                    "English".into()
                } else {
                    language.to_ascii_uppercase()
                });
            }
            let size = tag("size_categories:");
            if size.contains("<n<") || size.starts_with("n<") || size.starts_with("n>") {
                card.stat("Rows", size.replace("<n<", "–").trim_start_matches('n'));
            }
            // Hub descriptions can start with several Markdown headings and
            // end with a generated link back to the dataset page.
            let description = string(&data["description"])
                .split("… See the full description")
                .next()?
                .trim();
            text = description
                .split("\n\n")
                .map(str::trim)
                .find(|s| s.len() > 45 && !s.starts_with("http"))
                .unwrap_or(description);
            card
        }
        Hub::Space => {
            let mut card = Details::new(Kind::Space, owner);
            let meta = &data["cardData"];
            if let Some(value) = meta["title"].as_str().filter(|s| !s.trim().is_empty()) {
                title = value;
            }
            text = string(&meta["short_description"]);
            let sdk = label(string(&data["sdk"]));
            card.fact(format!("{sdk} {}", string(&meta["sdk_version"])).trim());
            card.fact(&license(string(&meta["license"])));
            let runtime = &data["runtime"];
            let stage = string(&runtime["stage"]);
            if !stage.is_empty() {
                card.stat("Status", &label(&stage.to_ascii_lowercase()));
            }
            let hardware = string(&runtime["hardware"]["current"]);
            if !hardware.is_empty() {
                let name = match hardware {
                    s if s.starts_with("zero-") => "ZeroGPU".into(),
                    "cpu-basic" => "CPU".into(),
                    "cpu-upgrade" => "CPU+".into(),
                    s => s.to_ascii_uppercase(),
                };
                card.stat("Hardware", &name);
            }
            card
        }
        _ => return None,
    };
    if kind != Hub::Space {
        card.fact(&license(tag("license:")));
        if data["gated"] == true || matches!(data["gated"].as_str(), Some("manual" | "auto")) {
            card.fact("Gated");
        }
        card.number("Downloads (30d)", &data["downloads"]);
    }
    card.number("Likes", &data["likes"]);
    let text = excerpt(text, 1200, 20);
    card.preview(
        title,
        &text.split_whitespace().collect::<Vec<_>>().join(" "),
    )
}

fn paper(data: &Value) -> Option<Preview> {
    let mut card = Details::new(Kind::Paper, &format!("arXiv {}", string(&data["id"])));
    let mut names = data["authors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["hidden"] != true)
        .filter_map(|a| a["name"].as_str());
    if let Some(first) = names.next() {
        let authors = match (names.next(), names.next()) {
            (Some(_), Some(_)) => format!("{first} et al."),
            (Some(second), None) => format!("{first} & {second}"),
            _ => first.into(),
        };
        card.fact(&authors);
    }
    if let Some(year) = string(&data["publishedAt"]).get(..4) {
        card.fact(year);
    }
    card.number("Models", &data["numTotalModels"]);
    card.number("Spaces", &data["numTotalSpaces"]);
    card.number("Upvotes", &data["upvotes"]);
    card.preview(
        string(&data["title"]),
        &string(&data["summary"]).replace('\n', " "),
    )
}

fn collection(data: &Value) -> Option<Preview> {
    if !public(data) {
        return None;
    }
    let mut card = Details::new(Kind::Collection, data["owner"]["name"].as_str()?);
    let mut items = data["items"]
        .as_array()?
        .iter()
        .filter(|item| item["private"] == false);
    if let Some(first) = items.next() {
        let name = string(&first["id"]);
        let label = match string(&first["type"]) {
            "model" => "Models",
            "dataset" => "Datasets",
            "space" => "Spaces",
            "paper" => "Papers",
            _ => "Public items",
        };
        let mut count = 1;
        let mut same = true;
        for item in items {
            count += 1;
            same &= item["type"] == first["type"];
        }
        card.fact(name.split_once('/').map_or(name, |(_, id)| id));
        card.stat(
            if same { label } else { "Public items" },
            &count.to_string(),
        );
    }
    card.number("Upvotes", &data["upvotes"]);
    card.preview(string(&data["title"]), string(&data["description"]))
}

fn profile(data: &Value) -> Option<Preview> {
    let (kind, id) = if let Some(name) = data["user"].as_str() {
        (Kind::Profile, name)
    } else {
        (Kind::Organization, data["name"].as_str()?)
    };
    let mut card = Details::new(kind, &format!("@{id}"));
    if let Some(n) = data["numFollowers"].as_u64() {
        card.fact(&format!("{} followers", compact(n)));
    }
    card.number("Models", &data["numModels"]);
    card.number("Datasets", &data["numDatasets"]);
    card.number("Spaces", &data["numSpaces"]);
    let full = string(&data["fullname"]);
    card.preview(
        if full.is_empty() { id } else { full },
        string(&data["details"]),
    )
}

fn discussion(data: &Value) -> Option<Preview> {
    let kind = if data["isPullRequest"] == true {
        Kind::PullRequest
    } else {
        Kind::Discussion
    };
    let mut card = Details::new(
        kind,
        &format!(
            "{} #{}",
            data["repo"]["name"].as_str()?,
            data["num"].as_u64()?
        ),
    );
    card.fact(&label(string(&data["status"])));
    card.fact(string(&data["author"]["name"]));
    let text = data["events"]
        .as_array()?
        .iter()
        .find(|e| e["type"] == "comment")
        .filter(|e| e["data"]["hidden"] == false)
        .map(|e| string(&e["data"]["latest"]["raw"]))
        .unwrap_or_default();
    card.preview(string(&data["title"]), text)
}

async fn api(client: &Client, path: &str, fields: &str) -> Result<Value> {
    let url = Url::parse_with_params(
        &format!("https://huggingface.co/api/{path}"),
        fields
            .split_ascii_whitespace()
            .map(|field| ("expand", field)),
    )
    .map_err(|_| "invalid Hub path")?;
    let data = http::hub_json(client, url).await?;
    if data["private"] == true || data["disabled"] == true || data["hidden"] == true {
        return Err("unavailable Hub page");
    }
    Ok(data)
}

pub(super) async fn fetch(client: &Client, kind: Hub, key: &str) -> Result<Preview> {
    use Hub::*;
    let page = match kind {
        Blog | Post => return web_page(client, kind, key).await,
        Paper => paper(&api(client, &format!("papers/{key}"), "").await?),
        Collection => collection(&api(client, &format!("collections/{key}"), "").await?),
        Profile => {
            // Single-segment URLs can also be legacy model aliases (e.g. gpt2).
            let mut result = None;
            for api_kind in ["organizations", "users"] {
                match api(client, &format!("{api_kind}/{key}/overview"), "").await {
                    Err("Hub not found") => continue,
                    reply => {
                        result = Some(reply?);
                        break;
                    }
                }
            }
            if let Some(data) = result {
                profile(&data)
            } else {
                repo(client, Model, key).await?
            }
        }
        Model | Dataset | Space => repo(client, kind, key).await?,
    };
    page.ok_or("no public Hub metadata")
}

async fn repo(client: &Client, kind: Hub, key: &str) -> Result<Option<Preview>> {
    // All supported Hub repo endpoints accept repeated expand parameters.
    // Avoid the default response, which can include a full file listing.
    let (group, fields) = match kind {
        Hub::Model => (
            "models",
            "gated tags downloads pipeline_tag library_name safetensors gguf",
        ),
        Hub::Dataset => ("datasets", "gated tags downloads description"),
        Hub::Space => ("spaces", "sdk runtime cardData visibility"),
        _ => return Ok(None),
    };
    if key.split('/').nth(2) == Some("discussions") {
        return Ok(discussion(
            &api(client, &format!("{group}/{key}"), "").await?,
        ));
    }
    let path = if let Some((id, revision)) = key.rsplit_once("/tree/") {
        format!("{group}/{id}/revision/{revision}")
    } else {
        format!("{group}/{key}")
    };
    let data = api(client, &path, &format!("private disabled likes {fields}")).await?;
    Ok(repository(kind, &data))
}

// Blog articles have their own cover images. Social posts include the
// public post data in the page, behind the generic Hub meta description.
async fn web_page(client: &Client, kind: Hub, key: &str) -> Result<Preview> {
    let path = format!("/{}{key}", kind.prefix());
    let url = Url::parse(&format!("https://huggingface.co{path}")).map_err(|_| "invalid page")?;
    let limit = if kind == Hub::Post {
        192 * 1024
    } else {
        32 * 1024
    };
    let bytes = http::prefix(client, url, limit).await?;
    let html = String::from_utf8_lossy(&bytes);
    if kind == Hub::Post {
        let props = html
            .split_once(r#"data-target="SocialPost" data-props=""#)
            .and_then(|(_, s)| s.split_once('"'))
            .ok_or("missing post")?
            .0;
        let props: Value = serde_json::from_str(&html_escape::decode_html_entities(props))
            .map_err(|_| "invalid post")?;
        let data = &props["socialPost"];
        if data["url"] != path || data["hidden"] == true || data["private"] == true {
            return Err("unavailable post");
        }
        let author = &data["author"];
        let mut post = Preview::author(
            author["fullname"].as_str(),
            author["name"].as_str().ok_or("missing author")?,
        );
        let raw = string(&data["rawContent"]);
        post.text = excerpt(raw, 6000, 100);
        post.truncated = raw != post.text;
        post.avatar = cdn_url(
            string(&author["avatarUrl"]),
            &["cdn-avatars.huggingface.co"],
        );
        post.published = timestamp(&data["publishedAt"]);
        post.language = data["identifiedLanguage"]["language"]
            .as_str()
            .map(str::to_string);
        post.counts.replies = data["numComments"].as_u64();
        post.counts.views = data["totalUniqueImpressions"].as_u64();
        for item in data["attachments"]
            .as_array()
            .into_iter()
            .flatten()
            .take(10)
        {
            let Some(url) = cdn_url(string(&item["url"]), &["cdn-uploads.huggingface.co"]) else {
                continue;
            };
            let (image, video) = match string(&item["type"]) {
                "image" => (url, None),
                "video" if url.ends_with(".mp4") => (
                    format!("https://cdn-thumbnails.huggingface.co/social-thumbnails{path}.png"),
                    Some(url),
                ),
                _ => continue,
            };
            let media = Media {
                image,
                video,
                dimensions: None,
                alt: excerpt(string(&item["alt"]), 500, 4),
            };
            post.media.push(media);
        }
        return Ok(post);
    }
    let head = scraper::Html::parse_fragment(&html);
    let meta = |name| {
        head.select(&scraper::Selector::parse(&format!("meta[property='og:{name}']")).ok()?)
            .next()?
            .attr("content")
    };
    let title = meta("title").ok_or("missing article title")?;
    let image = meta("image").and_then(|url| Media::new(url, &["huggingface.co"]));
    let text = meta("description")
        .filter(|s| !s.contains("democratize artificial intelligence"))
        .unwrap_or_default();
    Ok(Preview {
        title: excerpt(title, 200, 1),
        text: excerpt(text, 520, 4),
        media: image.into_iter().collect(),
        ..Preview::default()
    })
}
