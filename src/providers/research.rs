use super::{Client, Media, Preview, Result, array, count, html, http};
use crate::link::{Research, doi_path};
use crate::render::exact;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

mod archive;
mod arxiv;
mod doi;
mod openreview;
mod preprint;
mod pubmed;
mod video;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Details {
    pub authors: Vec<String>,
    pub venue: String,
    pub date: String,
    pub kind: String,
    pub topics: Vec<String>,
    pub facts: Vec<String>,
    pub doi: Option<String>,
    pub links: Vec<(String, String)>,
}

pub(super) async fn fetch(client: &Client, kind: Research, id: &str) -> Result<Preview> {
    use Research::*;
    match kind {
        Arxiv | AlphaXiv | AlphaXivSlug => arxiv::fetch(client, kind, id).await,
        PubMed | Pmc => pubmed::fetch(client, kind, id).await,
        Doi => doi::fetch(client, id).await,
        BioRxiv | MedRxiv => preprint::fetch(client, kind, id).await,
        Archive => archive::fetch(client, id).await,
        OpenReview => openreview::fetch(client, id).await,
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default().trim()
}

fn abstract_text(raw: &str) -> String {
    raw.split("<h4>")
        .map(|part| match part.split_once("</h4>") {
            Some((label, body)) => {
                let label = html::plain_text(label);
                let label = label.trim_end_matches(':').trim_end();
                let body = html::plain_text(body);
                if label.eq_ignore_ascii_case("abstract") || label.is_empty() {
                    body
                } else {
                    format!("{label}: {body}")
                }
            }
            None => html::plain_text(part),
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn date(raw: &str) -> String {
    use chrono::NaiveDate;
    let raw = raw.split('T').next().unwrap_or_default();
    let iso = match raw.len() {
        4 => format!("{raw}-01-01"),
        7 => format!("{raw}-01"),
        10 => raw.to_owned(),
        _ => return String::new(),
    };
    let Some(day) = NaiveDate::parse_from_str(&iso, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .and_then(|t| crate::render::date(t.and_utc().timestamp()))
    else {
        return String::new();
    };
    match raw.len() {
        4 => raw.to_owned(),
        7 => day[2..].to_owned(),
        _ => day,
    }
}

async fn json(client: &Client, endpoint: &str, ms: u32) -> Result<Value> {
    let url = Url::parse(endpoint).map_err(|_| "invalid research URL")?;
    serde_json::from_str(&http::get_for(client, url, ms).await?)
        .map_err(|_| "invalid research response")
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map_or_else(|| std::slice::from_ref(v), Vec::as_slice)
        .iter()
        .map(text)
        .filter(|s| !s.is_empty())
        .map(html::plain_text)
        .filter(|s| !s.is_empty())
        .collect()
}

impl Details {
    const NOTICES: [&str; 4] = [
        "Retracted Publication",
        "Retraction of Publication",
        "Expression of Concern",
        "Published Erratum",
    ];

    pub(crate) fn is_notice(&self) -> bool {
        Self::NOTICES.contains(&self.kind.as_str())
    }

    fn preview(self, title: &str, body: &str) -> Result<Preview> {
        if title.trim().is_empty() {
            return Err("missing research title");
        }
        Ok(Preview {
            title: title.trim().into(),
            text: body.trim().into(),
            research: Some(Box::new(self)),
            ..Preview::default()
        })
    }

    fn number(&mut self, value: &Value, label: &str) {
        if let Some(n) = count(value) {
            let suffix = if n == 1 { "" } else { "s" };
            self.facts.push(format!("{} {label}{suffix}", exact(n)));
        }
    }
}
