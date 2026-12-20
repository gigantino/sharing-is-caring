use super::{Client, Details, Media, Preview, Research, Result, array, doi_path, html, http};
use crate::link::{GitHub, Link, Post};
use crate::render::{compact, date};
use serde_json::Value;
use url::Url;

pub(super) async fn fetch(client: &Client, kind: Research, id: &str) -> Result<Preview> {
    let page = |host: &str| Url::parse(&format!("https://{host}/abs/{id}")).expect("fixed host");
    if kind == Research::AlphaXivSlug {
        let html = http::get_for(client, page("www.alphaxiv.org"), 3000).await?;
        return named_preview(id, &html).ok_or("missing alphaXiv paper");
    }
    let arxiv = http::get_for(client, page("arxiv.org"), 2100);
    let alpha = async {
        if kind == Research::AlphaXiv || !id.contains('/') {
            http::get_for(client, page("www.alphaxiv.org"), 1600)
                .await
                .ok()
        } else {
            None
        }
    };
    let (page, alpha) = futures_util::future::join(arxiv, alpha).await;
    preview(id, page.ok().as_deref(), alpha.as_deref()).ok_or("missing paper")
}

fn split_version(id: &str) -> (&str, Option<&str>) {
    match id.rsplit_once('v') {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
            (base, Some(n))
        }
        _ => (id, None),
    }
}

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Paper<'a> {
    html: &'a str,
    head: html::Head<'a>,
    version: Option<String>,
}

impl<'a> Paper<'a> {
    fn read(html: &'a str, id: &str, alpha: bool) -> Option<Self> {
        let head = html::metadata(html, Some(256 * 1024));
        let meta = |key| head.meta.iter().find_map(|tag| tag.meta(key));
        let (base, requested) = split_version(id);
        let mut version = None;
        let canonical = match meta("og:url") {
            Some(url) if alpha => Some(url.strip_prefix("https://www.alphaxiv.org/abs/")?),
            Some(url) => Some(url.strip_prefix("https://arxiv.org/abs/")?),
            None => None,
        };
        let citation = meta("citation_arxiv_id");
        citation.or(canonical)?;
        let pdf = meta("citation_pdf_url").and_then(|url| {
            let path = url
                .strip_prefix("https://pdfs.assets.alphaxiv.org/")
                .or_else(|| url.strip_prefix("https://arxiv.org/pdf/"))?;
            Some(path.strip_suffix(".pdf").unwrap_or(path))
        });
        for key in [citation, canonical, pdf].into_iter().flatten() {
            let (paper, rev) = split_version(key);
            if paper != base || (rev.is_some() && version.is_some() && version != rev) {
                return None;
            }
            version = version.or(rev);
        }
        if requested.is_some() && requested != version {
            return None;
        }
        let version = version.map(str::to_owned);
        Some(Self {
            html,
            head,
            version,
        })
    }

    fn meta(&self, key: &str) -> Option<&str> {
        self.head
            .meta
            .iter()
            .find_map(|tag| tag.meta(key))
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    fn date(&self, key: &str) -> Option<String> {
        let day = chrono::NaiveDate::parse_from_str(self.meta(key)?, "%Y/%m/%d").ok()?;
        date(day.and_hms_opt(0, 0, 0)?.and_utc().timestamp())
    }

    fn article(&self, base: &str) -> Option<Value> {
        self.html
            .split(r#"<script type="application/ld+json">"#)
            .skip(1)
            .filter_map(|script| {
                serde_json::from_str::<Value>(script.split_once("</script>")?.0).ok()
            })
            .find(|data| {
                data["@type"] == "ScholarlyArticle" && data["citation"]["identifier"] == base
            })
    }

    fn citations(&self, base: &str) -> Option<u64> {
        let (bib, count) = self.html.split_once(r#"",citationsCount:"#)?;
        let (_, url) = bib.rsplit_once("url={")?;
        let (url, end) = url.split_once('}')?;
        if url != format!("https://arxiv.org/abs/{base}") || end.len() > 16 {
            return None;
        }
        count.split_once(',')?.0.parse().ok()
    }

    fn poster(&self, base: &str, id: &str) -> Option<Media> {
        let url = self.meta("og:image")?;
        let path = url.split('?').next()?;
        let prefix = "https://api.alphaxiv.org/open-graph/v1/paper/";
        if path != format!("{prefix}{base}.png") && path != format!("{prefix}{id}.png") {
            return None;
        }
        let pinned = format!("{prefix}{id}.png{}", &url[path.len()..]);
        Media::new(&pinned, &["api.alphaxiv.org"])
    }
}

fn activity(article: &Value, citations: Option<u64>) -> Option<String> {
    let mut counts = Vec::new();
    let mut add = |label: &str, count: Option<u64>| {
        if let Some(n) = count {
            let suffix = if n == 1 { "" } else { "s" };
            counts.push(format!("{} {label}{suffix}", compact(n)));
        }
    };
    add("citation", citations);
    for stat in array(&article["interactionStatistic"]) {
        let label = match stat["interactionType"]["@type"].as_str() {
            Some("ViewAction") => "view",
            Some("LikeAction") => "like",
            _ => continue,
        };
        add(label, stat["userInteractionCount"].as_u64());
    }
    add("comment", article["commentCount"].as_u64());
    (!counts.is_empty()).then(|| format!("{} on alphaXiv", counts.join(" · ")))
}

fn named_preview(id: &str, html: &str) -> Option<Preview> {
    let paper = Paper {
        html,
        head: html::metadata(html, Some(256 * 1024)),
        version: None,
    };
    let url = format!("https://www.alphaxiv.org/abs/{id}");
    if paper.meta("og:url")? != url {
        return None;
    }
    let mut preview = record(id, id, None, Some(&paper), paper.article(id)?)?;
    if let Some(pdf) = paper.meta("citation_pdf_url")
        && pdf == format!("{url}.pdf")
    {
        preview
            .research
            .as_mut()?
            .links
            .push(("PDF".into(), pdf.into()));
    }
    Some(preview)
}

fn preview(id: &str, arxiv: Option<&str>, alpha: Option<&str>) -> Option<Preview> {
    let (base, _) = split_version(id);
    let arxiv = arxiv.and_then(|html| Paper::read(html, id, false));
    let alpha = alpha
        .and_then(|html| Paper::read(html, id, true))
        .filter(|other| {
            arxiv.as_ref().is_none_or(|p| {
                p.version.is_none() || other.version.is_none() || p.version == other.version
            })
        });
    let article = alpha
        .as_ref()
        .and_then(|a| a.article(base))
        .unwrap_or_default();
    let mut preview = record(id, base, arxiv.as_ref(), alpha.as_ref(), article)?;
    preview.fallback = arxiv.is_none() || (!id.contains('/') && alpha.is_none());
    Some(preview)
}

fn record(
    id: &str,
    base: &str,
    arxiv: Option<&Paper<'_>>,
    alpha: Option<&Paper<'_>>,
    article: Value,
) -> Option<Preview> {
    let pinned = id != base;
    let paper = if pinned { arxiv? } else { arxiv.or(alpha)? };
    let fallback = (!pinned).then_some(&article);
    let title = clean(
        paper
            .meta("citation_title")
            .or_else(|| fallback?["headline"].as_str())
            .or_else(|| paper.meta("og:title"))?,
    );
    let text = paper
        .meta("citation_abstract")
        .or_else(|| arxiv?.meta("og:description"))
        .or_else(|| fallback?["abstract"].as_str())?
        .split("\n\n")
        .map(clean)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    if title.is_empty() || text.is_empty() {
        return None;
    }
    let mut authors: Vec<_> = paper
        .head
        .meta
        .iter()
        .filter_map(|tag| tag.meta("citation_author"))
        .map(|s| match s.split_once(", ") {
            Some((last, first)) if arxiv.is_some() => clean(&format!("{first} {last}")),
            _ => clean(s),
        })
        .filter(|s| !s.is_empty())
        .collect();
    if authors.is_empty()
        && let Some(available) = fallback
    {
        authors.extend(
            array(&available["author"])
                .filter_map(|a| a["name"].as_str())
                .map(clean)
                .filter(|s| !s.is_empty()),
        );
    }
    let mut details = Details {
        authors,
        date: paper
            .date("citation_date")
            .or_else(|| paper.date("citation_publication_date"))
            .or_else(|| {
                fallback?["datePublished"]
                    .as_str()?
                    .split('T')
                    .next()
                    .map(super::date)
            })
            .unwrap_or_default(),
        kind: "Preprint".into(),
        doi: paper
            .meta("citation_doi")
            .filter(|doi| doi_path(doi).is_some())
            .map(str::to_owned),
        ..Details::default()
    };
    if !pinned && let Some(n) = &paper.version {
        details.facts.push(format!("v{n}"));
    }
    if let Some(revised) = paper.date("citation_online_date")
        && revised != details.date
    {
        details.facts.push(format!("Revised {revised}"));
    }
    if let Some(page) = arxiv {
        table(page, base, &title, &mut details);
    }
    if let Some(activity) = activity(&article, alpha.and_then(|a| a.citations(base))) {
        details.facts.push(activity);
    }
    let mut preview = Preview {
        title,
        text,
        research: Some(Box::new(details)),
        ..Preview::default()
    };
    if let Some(alpha) = alpha {
        if let Some(mut poster) = alpha.poster(base, id) {
            poster.alt = preview.title.clone();
            preview.media.push(poster);
        }
        super::video::attach(&mut preview, alpha.html);
    }
    Some(preview)
}

fn table(paper: &Paper<'_>, base: &str, title: &str, details: &mut Details) {
    let Some(tags) = html::div(paper.html, "abs", 256 * 1024) else {
        return;
    };
    let value = |i| clean(&html::text(&tags, i).collect::<String>());
    let version = paper
        .version
        .as_ref()
        .map_or_else(|| base.to_owned(), |v| format!("{base}v{v}"));
    let html = format!("https://arxiv.org/html/{version}");
    let mut journal = false;
    for (i, tag) in tags.iter().enumerate() {
        if tag.has_class("label") {
            journal = value(i).starts_with("Journal reference");
        } else if tag.has_class("jref") && journal {
            let citation = value(i);
            details.venue = citation
                .split_once(title)
                .and_then(|(_, tail)| tail.strip_prefix(". In "))
                .unwrap_or(&citation)
                .to_owned();
        } else if tag.has_class("subjects") {
            details.topics = value(i)
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
        } else if tag.has_class("comments") {
            let comment = value(i)
                .replace("this https URL", "")
                .replace("this http URL", "");
            let comment = comment.trim_end_matches([' ', ':', ',']);
            if !comment.is_empty() {
                details.facts.push(comment.into());
            }
        }
        let Some(url) = tag.attr("href") else {
            continue;
        };
        if url == html {
            details.links.push(("HTML".into(), html.clone()));
        } else if url.starts_with("https://")
            && let Some(link) = Link::parse(url)
        {
            let label = match link.post {
                Post::GitHub(GitHub::Repository, _) => "Code",
                Post::Research(Research::OpenReview, _) => "OpenReview",
                _ => continue,
            };
            if !details.links.iter().any(|(s, _)| s == label) {
                details.links.push((label.into(), link.original));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARXIV: &str = r#"<head>
        <meta property="og:url" content="https://arxiv.org/abs/1706.03762v7">
        <meta name="citation_arxiv_id" content="1706.03762">
        <meta name="citation_title" content="Text &amp; diagrams">
        <meta name="citation_author" content="Lee, Alex">
        <meta name="citation_author" content="Blair, Sarah">
        <meta name="citation_date" content="2017/06/12">
        <meta name="citation_online_date" content="2023/08/02">
        <meta name="citation_doi" content="10.1000/example">
        <meta name="citation_abstract" content="The full
            text, with inequality x &lt; y. Final sentence.">
        </head><div id="abs">
        <a href="https://arxiv.org/html/1706.03762v7">HTML</a>
        <table>
        <tr><td class="label">Report&nbsp;number:</td><td class="jref">No. 2</td></tr>
        <tr><td class="label">Journal&nbsp;reference:</td><td class="jref">A. Lee and S. Blair. Text &amp; diagrams. In Example 2020</td></tr>
        <tr><td class="subjects"><span>Language (cs.CL)</span>; Learning (cs.LG)</td></tr>
        <tr><td class="comments mathjax">15 pages, 5 figures
            <a href="https://openreview.net/forum?id=Example42">this https URL</a>
            <a href="https://github.com/owner/paper">this https URL</a>
        </td></tr></table></div>"#;
    const ALPHA: &str = r#"<head>
        <meta property="og:url" content="https://www.alphaxiv.org/abs/1706.03762">
        <meta property="og:image" content="https://api.alphaxiv.org/open-graph/v1/paper/1706.03762.png?v=2">
        <meta property="og:description" content="A generated summary…">
        <meta name="citation_pdf_url" content="https://pdfs.assets.alphaxiv.org/1706.03762v7.pdf">
        <meta name="citation_title" content="Text &amp; diagrams">
        <meta name="citation_author" content="Alex Lee">
        <meta name="citation_publication_date" content="2023/8/2">
        <script type="application/ld+json">{"@type":"WebPage"}</script>
        <script type="application/ld+json">{"@type":"ScholarlyArticle",
        "citation":{"identifier":"1706.03762"},"abstract":"Original abstract.",
        "interactionStatistic":[{"interactionType":{"@type":"ViewAction"},"userInteractionCount":2031}],
        "commentCount":1}</script></head>
        <script>data={citation:"url={https://arxiv.org/abs/1706.03762}, \n}",citationsCount:89,other:null}</script>"#;

    #[test]
    fn combines_matching_sources_without_replacing_the_abstract() {
        let p = preview("1706.03762", Some(ARXIV), Some(ALPHA)).unwrap();
        assert_eq!(p.title, "Text & diagrams");
        assert_eq!(
            p.text,
            "The full text, with inequality x < y. Final sentence."
        );
        let d = p.research.unwrap();
        assert_eq!(d.authors, ["Alex Lee", "Sarah Blair"]);
        assert_eq!(d.venue, "Example 2020");
        assert_eq!(d.date, "12 Jun 2017");
        assert_eq!(d.doi.as_deref(), Some("10.1000/example"));
        assert_eq!(d.topics, ["Language (cs.CL)", "Learning (cs.LG)"]);
        assert_eq!(
            d.facts,
            [
                "v7",
                "Revised 2 Aug 2023",
                "15 pages, 5 figures",
                "89 citations · 2K views · 1 comment on alphaXiv"
            ]
        );
        assert_eq!(
            d.links
                .iter()
                .map(|(label, _)| label.as_str())
                .collect::<Vec<_>>(),
            ["HTML", "OpenReview", "Code"]
        );
        assert_eq!(
            p.media[0].image,
            "https://api.alphaxiv.org/open-graph/v1/paper/1706.03762.png?v=2"
        );
    }

    #[test]
    fn fallback_uses_alpha_original_and_version_specific_artwork() {
        assert!(preview("1706.03762v7", None, Some(ALPHA)).is_none());
        let p = preview("1706.03762", None, Some(ALPHA)).unwrap();
        assert_eq!(p.text, "Original abstract.");
        let d = p.research.unwrap();
        assert_eq!(d.authors, ["Alex Lee"]);
        assert_eq!(d.date, "2 Aug 2023");
        assert_eq!(
            preview("1706.03762v7", Some(ARXIV), Some(ALPHA))
                .unwrap()
                .media[0]
                .image,
            "https://api.alphaxiv.org/open-graph/v1/paper/1706.03762v7.png?v=2"
        );
        let bad = ALPHA.replace("ScholarlyArticle", "Article");
        assert!(preview("1706.03762", None, Some(&bad)).is_none());
    }

    #[test]
    fn ignores_mismatched_metadata_and_unrelated_artwork() {
        assert!(preview("1706.03762v1", Some(ARXIV), Some(ALPHA)).is_none());
        assert!(preview("1810.04805", Some(ARXIV), Some(ALPHA)).is_none());
        let stale = ALPHA.replace("v7.pdf", "v2.pdf");
        let p = preview("1706.03762", Some(ARXIV), Some(&stale)).unwrap();
        assert!(p.media.is_empty());
        assert_eq!(p.research.unwrap().facts.len(), 3);
        let other = ALPHA.replace("1706.03762.png", "1810.04805.png").replace(
            "url={https://arxiv.org/abs/1706.03762}",
            "url={https://arxiv.org/abs/1810.04805}",
        );
        let p = preview("1706.03762", None, Some(&other)).unwrap();
        assert!(p.media.is_empty());
        assert!(
            p.research
                .unwrap()
                .facts
                .iter()
                .all(|s| !s.contains("citation"))
        );
    }
}
