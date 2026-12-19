use super::{Client, Details, Preview, Research, Result, array, date, html, http, json, text};
use serde_json::Value;
use url::Url;

pub(super) async fn by_doi(client: &Client, doi: &str) -> Result<Option<Preview>> {
    if doi.contains(['"', '\\']) {
        return Err("unsupported DOI");
    }
    search(client, Research::Doi, doi, &format!("DOI:\"{doi}\"")).await
}

pub(super) async fn fetch(client: &Client, kind: Research, id: &str) -> Result<Preview> {
    let (query, source) = match kind {
        Research::PubMed => (format!("EXT_ID:{id} AND SRC:MED"), "pubmed"),
        Research::Pmc => (format!("PMCID:{id}"), "pmcoa"),
        _ => return Err("unsupported record"),
    };
    let mut result = search(client, kind, id, &query)
        .await
        .and_then(|record| record.ok_or("missing record"));
    if result.as_ref().is_ok_and(|p| !p.text.is_empty()) {
        return result;
    }
    let abstract_data = fetch_bioc(client, source, id);
    if let Ok(item) = &mut result {
        match abstract_data.await {
            Ok(Some(extra)) => item.text = extra.text,
            Ok(None) => {}
            Err(_) => item.fallback = true,
        }
        return result;
    }
    let uid = id.strip_prefix("PMC").unwrap_or(id);
    let db = if kind == Research::Pmc {
        "pmc"
    } else {
        "pubmed"
    };
    let endpoint = format!(
        "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/esummary.fcgi?db={db}&id={uid}&retmode=json"
    );
    let (meta, data) =
        futures_util::future::join(json(client, &endpoint, 1600), abstract_data).await;
    let fallback = data.ok().flatten();
    if let Ok(meta) = meta
        && let Some(mut item) = summary(&meta["result"][uid], kind, uid)
    {
        if let Some(extra) = fallback {
            item.text = extra.text;
        }
        item.fallback = true;
        return Ok(item);
    }
    if let Some(item) = fallback {
        return Ok(item);
    }
    result
}

async fn fetch_bioc(client: &Client, source: &str, id: &str) -> Result<Option<Preview>> {
    let url = Url::parse(&format!(
        "https://www.ncbi.nlm.nih.gov/research/bionlp/RESTful/{source}.cgi/BioC_json/{id}/unicode"
    ))
    .map_err(|_| "invalid BioC URL")?;
    let raw = http::get_for(client, url, 1600).await?;
    if raw
        .trim_start()
        .starts_with("[Error] : No result can be found")
    {
        return Ok(None);
    }
    let data = serde_json::from_str(&raw).map_err(|_| "invalid BioC response")?;
    bioc(&data, id).map(Some).ok_or("invalid BioC record")
}

async fn search(client: &Client, kind: Research, id: &str, query: &str) -> Result<Option<Preview>> {
    let url = Url::parse_with_params(
        "https://www.ebi.ac.uk/europepmc/webservices/rest/search",
        [
            ("query", query),
            ("resultType", "core"),
            ("format", "json"),
            ("pageSize", "1"),
        ],
    )
    .map_err(|_| "invalid query")?;
    let data = json(client, url.as_str(), 2100).await?;
    if data["hitCount"] == 0 {
        return Ok(None);
    }
    record(&data["resultList"]["result"][0], kind, id)
        .map(Some)
        .ok_or("invalid record")
}

fn publication_type(item: &Value) -> String {
    let types = item
        .get("pubtype")
        .unwrap_or(&item["pubTypeList"]["pubType"]);
    for label in Details::NOTICES.into_iter().chain([
        "Preprint",
        "Meta-Analysis",
        "Systematic Review",
        "Randomized Controlled Trial",
        "Clinical Trial Protocol",
        "Clinical Trial",
        "Observational Study",
        "Practice Guideline",
        "Case Reports",
        "Review",
        "Editorial",
        "Letter",
        "Abstract",
        "Journal Article",
    ]) {
        if array(types).any(|t| text(t).eq_ignore_ascii_case(label)) {
            return label.into();
        }
    }
    if item["source"] == "PPR" {
        "Preprint"
    } else {
        "Article"
    }
    .into()
}

fn publication_date(item: &Value) -> String {
    let precise = date(text(&item["electronicPublicationDate"]));
    if !precise.is_empty() {
        return precise;
    }
    let mut raw = text(&item["firstPublicationDate"]);
    if let Some(month) = raw.strip_suffix("-01")
        && month.len() == 7
        && !text(&item["journalInfo"]["dateOfPublication"]).is_empty()
    {
        raw = if item["journalInfo"]["monthOfPublication"] == 0 {
            text(&item["pubYear"])
        } else {
            month
        };
    }
    let first = date(raw);
    if first.is_empty() {
        date(text(&item["pubYear"]))
    } else {
        first
    }
}

fn record(item: &Value, kind: Research, id: &str) -> Option<Preview> {
    let pmid = text(&item["pmid"]);
    let pmcid = text(&item["pmcid"]);
    let doi = text(&item["doi"]);
    let matches = match kind {
        Research::PubMed => {
            item["source"] == "MED" && item["id"] == id && (pmid.is_empty() || pmid == id)
        }
        Research::Pmc => pmcid == id,
        Research::Doi => doi.eq_ignore_ascii_case(id),
        _ => false,
    };
    let title = html::plain_text(text(&item["title"]));
    if !matches || title.is_empty() {
        return None;
    }
    let mut authors: Vec<_> = array(&item["authorList"]["author"])
        .map(|a| {
            let first = text(&a["firstName"]);
            let last = text(&a["lastName"]);
            if !first.is_empty() && !last.is_empty() {
                format!("{first} {last}")
            } else if !text(&a["fullName"]).is_empty() {
                text(&a["fullName"]).to_owned()
            } else {
                text(&a["collectiveName"]).to_owned()
            }
        })
        .filter(|a| !a.is_empty())
        .collect();
    if authors.is_empty() {
        authors.extend(
            text(&item["authorString"])
                .split(", ")
                .filter(|s| !s.is_empty())
                .map(String::from),
        );
    }
    let journal = &item["journalInfo"];
    let mut venue = text(&journal["journal"]["title"]);
    if venue.is_empty() {
        venue = text(&item["journalTitle"]);
    }
    let mut details = Details {
        authors,
        venue: venue.into(),
        date: publication_date(item),
        kind: publication_type(item),
        doi: (!doi.is_empty()).then(|| doi.into()),
        ..Details::default()
    };
    let mut issue = text(&journal["volume"]).to_owned();
    let number = text(&journal["issue"]);
    if !number.is_empty() {
        issue.push_str(&format!("({number})"));
    }
    let pages = text(&item["pageInfo"]);
    if !pages.is_empty() {
        if !issue.is_empty() {
            issue.push_str(": ");
        }
        issue.push_str(pages);
    }
    if !issue.is_empty() {
        details.facts.push(issue);
    }
    details.number(&item["citedByCount"], "citation");
    if item["isOpenAccess"] == "Y" {
        details.facts.push("Open access".into());
    }
    details.topics = array(&item["keywordList"]["keyword"])
        .map(text)
        .chain(
            array(&item["meshHeadingList"]["meshHeading"])
                .filter(|m| m["majorTopic_YN"] == "Y")
                .map(|m| text(&m["descriptorName"])),
        )
        .filter(|s| !s.is_empty())
        .take(8)
        .map(String::from)
        .collect();
    add_links(&mut details, kind, pmid, pmcid, item["hasPDF"] == "Y");
    details
        .preview(&title, &super::abstract_text(text(&item["abstractText"])))
        .ok()
}

fn summary(item: &Value, kind: Research, uid: &str) -> Option<Preview> {
    if text(&item["uid"]) != uid {
        return None;
    }
    let article_id = |labels: &[&str]| {
        array(&item["articleids"])
            .find(|a| labels.contains(&text(&a["idtype"])))
            .map(|x| text(&x["value"]))
            .unwrap_or_default()
    };
    let doi = article_id(&["doi"]);
    let mut details = Details {
        authors: array(&item["authors"])
            .map(|a| text(&a["name"]))
            .filter(|n| !n.is_empty())
            .map(String::from)
            .collect(),
        date: [text(&item["epubdate"]), text(&item["pubdate"])]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_default()
            .into(),
        venue: text(&item["fulljournalname"]).into(),
        kind: publication_type(item),
        doi: (!doi.is_empty()).then(|| doi.into()),
        ..Details::default()
    };
    add_links(
        &mut details,
        kind,
        article_id(&["pubmed", "pmid"]),
        article_id(&["pmc", "pmcid"]),
        false,
    );
    details
        .preview(&html::plain_text(text(&item["title"])), "")
        .ok()
}

fn add_links(details: &mut Details, kind: Research, pmid: &str, pmcid: &str, pdf: bool) {
    let links = &mut details.links;
    let valid = |s: &str| !s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_digit());
    if kind != Research::PubMed && valid(pmid) {
        links.push((
            "PubMed".into(),
            format!("https://pubmed.ncbi.nlm.nih.gov/{pmid}/"),
        ));
    }
    if pmcid.strip_prefix("PMC").is_some_and(valid) {
        let url = format!("https://pmc.ncbi.nlm.nih.gov/articles/{pmcid}/");
        if kind != Research::Pmc {
            links.push(("Full text".into(), url.clone()));
        }
        if pdf {
            links.push(("PDF".into(), format!("{url}pdf/")));
        }
    }
}

fn bioc(data: &Value, id: &str) -> Option<Preview> {
    let doc = &data[0]["documents"][0];
    let pmc = id.strip_prefix("PMC");
    let source = if pmc.is_some() { "PMC" } else { "PubMed" };
    if data[0]["source"] != source || doc["id"] != pmc.unwrap_or(id) {
        return None;
    }
    let passages = &doc["passages"];
    let title = array(passages)
        .find(|p| p["infons"]["type"] == if pmc.is_some() { "front" } else { "title" })?;
    let info = &title["infons"];
    let mut details = Details::default();
    if pmc.is_some() {
        let doi = text(&info["article-id_doi"]);
        details.doi = (!doi.is_empty()).then(|| doi.to_owned());
        details.date = date(text(&info["year"]));
        add_links(
            &mut details,
            Research::Pmc,
            text(&info["article-id_pmid"]),
            id,
            false,
        );
        let mut names: Vec<_> = info
            .as_object()?
            .iter()
            .filter_map(|(key, value)| {
                let index = key.strip_prefix("name_")?.parse::<u32>().ok()?;
                let fields = text(value).split(';');
                let part = |key| {
                    fields
                        .clone()
                        .find_map(|s| s.trim().strip_prefix(key))
                        .unwrap_or_default()
                };
                let name = format!("{} {}", part("given-names:"), part("surname:"));
                (!name.trim().is_empty()).then(|| (index, name.trim().to_owned()))
            })
            .collect();
        names.sort_by_key(|(i, _)| *i);
        details.authors = names.into_iter().map(|(_, n)| n).collect();
    }
    let title = text(&title["text"]);
    let body = array(passages)
        .filter(|p| p["infons"]["type"] == "abstract" || p["infons"]["section_type"] == "ABSTRACT")
        .map(|p| text(&p["text"]))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (!title.is_empty()).then(|| Preview {
        title: title.into(),
        text: body,
        research: Some(Box::new(details)),
        fallback: true,
        ..Preview::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn structured_abstract_keeps_sections_and_full_text() {
        let body = "More detail. ".repeat(320);
        let item = json!({
            "id": "42", "source": "MED", "pmid": "42", "pmcid": "PMC49", "doi": "10.1234/abc",
            "title": "Learning &amp; memory", "abstractText": format!("<h4>Aim</h4>Read <i>carefully</i>.<h4>Results:</h4>{body}End."),
            "authorList": {"author": [{"firstName":"Ana","lastName":"Lee"},{"collectiveName":"R Group"}]},
            "journalInfo":{"volume":"3","issue":"1","journal":{"title":"Research"}},
            "pageInfo":"11–13", "electronicPublicationDate":"2024-02-29", "citedByCount":1120,
            "pubTypeList":{"pubType":["Journal Article","Systematic Review"]},
            "keywordList":{"keyword":["Reading"]}, "isOpenAccess":"Y", "hasPDF":"Y"
        });
        let preview = record(&item, Research::PubMed, "42").unwrap();
        assert_eq!(preview.title, "Learning & memory");
        assert_eq!(
            preview.text,
            format!("Aim: Read carefully.\nResults: {body}End.")
        );
        let details = preview.research.unwrap();
        assert_eq!(details.authors, ["Ana Lee", "R Group"]);
        assert_eq!(details.date, "29 Feb 2024");
        assert_eq!(details.venue, "Research");
        assert_eq!(details.kind, "Systematic Review");
        assert_eq!(details.topics, ["Reading"]);
        assert_eq!(
            details.facts,
            ["3(1): 11–13", "1,120 citations", "Open access"]
        );
        assert_eq!(
            details.links[1].1,
            "https://pmc.ncbi.nlm.nih.gov/articles/PMC49/pdf/"
        );
        let pmc = record(&item, Research::Pmc, "PMC49").unwrap();
        assert_eq!(
            pmc.research.unwrap().links[0].1,
            "https://pubmed.ncbi.nlm.nih.gov/42/"
        );
        assert!(record(&item, Research::Doi, "10.1234/ABC").is_some());
        assert!(record(&item, Research::Doi, "10.1234/abcd").is_none());
        assert!(record(&item, Research::PubMed, "43").is_none());
        assert!(record(&item, Research::Pmc, "PMC42").is_none());
    }

    #[test]
    fn pmc_only_records_keep_retractions_visible_and_reject_bad_crosslinks() {
        let item = json!({
            "source": "PMC", "pmcid": "PMC7", "pmid": "7/elsewhere", "title": "Paper",
            "pubTypeList":{"pubType":["Journal Article","Retracted Publication"]},
            "firstPublicationDate":"2011-01-01","pubYear":"2011",
            "journalInfo":{"monthOfPublication":0,"dateOfPublication":"2011"}
        });
        let details = record(&item, Research::Pmc, "PMC7")
            .unwrap()
            .research
            .unwrap();
        assert_eq!(details.kind, "Retracted Publication");
        assert_eq!(details.date, "2011");
        assert!(details.links.is_empty());
    }

    #[test]
    fn fallback_matches_source_and_id_and_omits_the_article_body() {
        let data = json!([{"source":"PMC","documents":[{"id":"7","passages":[
            {"infons":{"type":"front"},"text":"Paper"},
            {"infons":{"type":"abstract_title_1","section_type":"ABSTRACT"},"text":"Overview"},
            {"infons":{"type":"abstract"},"text":"Summary."},
            {"infons":{"type":"paragraph","section_type":"INTRO"},"text":"Full article."}
        ]}]}]);
        let preview = bioc(&data, "PMC7").unwrap();
        assert_eq!(preview.text, "Overview\nSummary.");
        assert!(preview.fallback);
        assert!(bioc(&data, "PMC8").is_none());
        assert!(bioc(&data, "7").is_none());
    }
}
