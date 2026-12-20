use super::{Link, PATH, Post, handle, query};
use percent_encoding::{percent_decode_str, utf8_percent_encode};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Research {
    Arxiv,
    AlphaXiv,
    PubMed,
    Pmc,
    Doi,
    BioRxiv,
    MedRxiv,
    Archive,
    OpenReview,
    AlphaXivSlug,
}

impl Research {
    pub fn site(self) -> &'static str {
        match self {
            Self::Arxiv => "arXiv",
            Self::AlphaXiv | Self::AlphaXivSlug => "alphaXiv",
            Self::PubMed => "PubMed",
            Self::Pmc => "PubMed Central",
            Self::Doi => "DOI",
            Self::BioRxiv => "bioRxiv",
            Self::MedRxiv => "medRxiv",
            Self::Archive => "Internet Archive",
            Self::OpenReview => "OpenReview",
        }
    }

    fn link(self, id: &str, target: String, path: String) -> Link {
        Link::new(
            Post::Research(self, id.to_owned()),
            format!("https://{target}"),
            path,
        )
    }
}

pub(super) fn platform(
    host: &str,
    path: &[&str],
    params: &str,
    fragment: Option<&str>,
) -> Option<Link> {
    let (alias, parts) = match (host, path) {
        ("arxiv.org" | "export.arxiv.org", ["abs" | "pdf" | "html", ..]) => ("arxiv", path),
        ("alphaxiv.org", _) => ("alpha", path),
        ("pubmed.ncbi.nlm.nih.gov", _) => ("pubmed", path),
        ("ncbi.nlm.nih.gov", ["pubmed", rest @ ..]) => ("pubmed", rest),
        ("pmc.ncbi.nlm.nih.gov", ["articles", rest @ ..])
        | ("ncbi.nlm.nih.gov", ["pmc", "articles", rest @ ..]) => ("pmc", rest),
        ("doi.org" | "dx.doi.org", _) => ("doi", path),
        ("biorxiv.org", ["content", rest @ ..]) => ("biorxiv", rest),
        ("medrxiv.org", ["content", rest @ ..]) => ("medrxiv", rest),
        ("archive.org", ["details", rest @ ..]) => ("archive", rest),
        ("openreview.net", [view @ ("forum" | "pdf")]) => {
            let id = query(params, "id")?;
            return short("openreview", &[view, &id], params, fragment);
        }
        _ => return None,
    };
    short(alias, parts, params, fragment)
}

pub(super) fn short(
    alias: &str,
    path: &[&str],
    params: &str,
    fragment: Option<&str>,
) -> Option<Link> {
    use Research::*;
    let mut link = match (alias, path) {
        ("arxiv" | "alpha", _) => arxiv(alias, path)?,
        ("pubmed", [id]) if positive(id, 10) => PubMed.link(
            id,
            format!("pubmed.ncbi.nlm.nih.gov/{id}/"),
            format!("/pubmed/{id}"),
        ),
        ("pmc", [id]) => {
            let n = id
                .strip_prefix("PMC")
                .or_else(|| id.strip_prefix("pmc"))
                .unwrap_or(id);
            if !positive(n, 10) {
                return None;
            }
            let id = format!("PMC{n}");
            Pmc.link(
                &id,
                format!("pmc.ncbi.nlm.nih.gov/articles/{id}/"),
                format!("/pmc/{id}"),
            )
        }
        ("doi", _) => {
            let raw = path.join("/");
            let doi = percent_decode_str(&raw).decode_utf8().ok()?;
            let encoded = doi_path(&doi)?;
            Doi.link(
                &doi,
                format!("doi.org/{encoded}"),
                format!("/doi/{encoded}"),
            )
        }
        ("biorxiv" | "medrxiv", [prefix @ ("10.1101" | "10.64898"), item]) => {
            let site = if alias == "biorxiv" { BioRxiv } else { MedRxiv };
            let name = [
                ".full.pdf",
                ".full",
                ".abstract",
                ".article-info",
                ".figures-only",
                ".full-text",
                ".supplementary-material",
                ".article-metrics",
            ]
            .iter()
            .find_map(|s| item.strip_suffix(s))
            .unwrap_or(item);
            let base = unversioned(name)?;
            let mut fields = base.rsplit('.');
            let serial = fields.next()?;
            if !digits(serial) || !matches!(serial.len(), 6 | 8) {
                return None;
            }
            if let Some(day) = fields.next() {
                let (month, year) = (fields.next()?, fields.next()?);
                if fields.next().is_some()
                    || year.len() != 4
                    || !digits(year)
                    || !date_part(month, 12)
                    || !date_part(day, 31)
                {
                    return None;
                }
            }
            let key = format!("{prefix}/{name}");
            site.link(
                &key,
                format!("www.{alias}.org/content/{prefix}/{item}"),
                format!("/{alias}/{prefix}/{item}"),
            )
        }
        ("archive", [id, tail @ ..]) if handle(id, 100, "-_.") && !id.starts_with('.') => {
            let valid = match tail {
                [] => true,
                ["page", page] | ["page", page, "mode", "1up" | "2up"] => handle(page, 24, "-_"),
                ["mode", "1up" | "2up"] => true,
                _ => false,
            };
            if !valid {
                return None;
            }
            let path = path.join("/");
            Archive.link(
                id,
                format!("archive.org/details/{path}"),
                format!("/archive/{path}"),
            )
        }
        ("openreview", [id] | ["pdf" | "forum", id]) if handle(id, 64, "_-") => {
            let (view, prefix) = if matches!(path, ["pdf", _]) {
                ("pdf", "pdf/")
            } else {
                ("forum", "")
            };
            let mut link = OpenReview.link(
                id,
                format!("openreview.net/{view}?id={id}"),
                format!("/openreview/{prefix}{id}"),
            );
            if view == "forum"
                && let Some(note) = query(params, "noteId").filter(|s| handle(s, 64, "_-"))
            {
                link.original.push_str(&format!("&noteId={note}"));
                link.share_path.push_str(&format!("?noteId={note}"));
            }
            link
        }
        _ => return None,
    };
    let separator = if link.share_path.contains('?') {
        '&'
    } else {
        '?'
    };
    if let Some(page) = fragment
        .and_then(|s| s.strip_prefix("page="))
        .map(str::to_owned)
        .or_else(|| query(params, "page"))
        .filter(|s| positive(s, 6))
    {
        link.original.push_str(&format!("#page={page}"));
        link.share_path.push_str(&format!("{separator}page={page}"));
    } else if let Some(section) = fragment
        .map(str::to_owned)
        .or_else(|| query(params, "section"))
        .filter(|s| handle(s, 128, "-_.:"))
    {
        link.original.push_str(&format!("#{section}"));
        link.share_path
            .push_str(&format!("{separator}section={section}"));
    }
    Some(link)
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

fn date_part(s: &str, max: u8) -> bool {
    s.len() == 2 && digits(s) && s.parse::<u8>().is_ok_and(|n| (1..=max).contains(&n))
}

fn positive(s: &str, max: usize) -> bool {
    s.len() <= max && !s.starts_with('0') && digits(s)
}

fn unversioned(s: &str) -> Option<&str> {
    match s.rsplit_once('v') {
        Some((base, v)) => positive(v, 5).then_some(base),
        None => Some(s),
    }
}

fn alpha_slug(id: &str) -> bool {
    let Some((month, slug)) = id.split_once('.') else {
        return false;
    };
    month.len() == 4
        && digits(month)
        && date_part(&month[2..], 12)
        && handle(slug, 160, "-")
        && slug.bytes().any(|c| c.is_ascii_alphabetic())
        && (slug.starts_with(|c: char| c.is_ascii_alphabetic()) || slug.contains('-'))
        && slug.split('-').all(|part| !part.is_empty())
}

fn arxiv(alias: &str, parts: &[&str]) -> Option<Link> {
    let (site, host) = if alias == "alpha" {
        (Research::AlphaXiv, "www.alphaxiv.org")
    } else {
        (Research::Arxiv, "arxiv.org")
    };
    let (locale, parts) = match parts {
        [
            lang @ ("de" | "es" | "fr" | "hi" | "ja" | "ko" | "ru" | "zh"),
            rest @ ..,
        ] if site == Research::AlphaXiv => (format!("{lang}/"), rest),
        _ => (String::new(), parts),
    };
    let (view, parts) = match parts {
        [view @ ("abs" | "html" | "pdf"), rest @ ..] => (*view, rest),
        ["overview", rest @ ..] if site == Research::AlphaXiv => ("overview", rest),
        _ => ("abs", parts),
    };
    let raw = parts.last()?;
    let (name, ext) = match view {
        "pdf" => (raw.strip_suffix(".pdf").unwrap_or(raw), ""),
        "abs" if site == Research::AlphaXiv => [".md", ".pdf"]
            .into_iter()
            .find_map(|ext| raw.strip_suffix(ext).map(|name| (name, ext)))
            .unwrap_or((*raw, "")),
        _ => (*raw, ""),
    };
    let short = if view == "abs" {
        String::new()
    } else {
        format!("{view}/")
    };
    if site == Research::AlphaXiv && parts.len() == 1 && alpha_slug(name) {
        return Some(Research::AlphaXivSlug.link(
            name,
            format!("{host}/{locale}{view}/{name}{ext}"),
            format!("/{alias}/{locale}{short}{name}{ext}"),
        ));
    }
    let base = unversioned(name)?;
    let (month, seq, id) = match parts {
        [_] => {
            let (month, seq) = base.split_once('.')?;
            let width = if ("0704"..="1412").contains(&month) {
                4
            } else {
                5
            };
            if seq.len() != width {
                return None;
            }
            (month, seq, name.to_owned())
        }
        [archive, _]
            if handle(archive, 24, "-.")
                && archive.starts_with(|c: char| c.is_ascii_alphabetic())
                && base.len() == 7
                && digits(base) =>
        {
            let archive = match archive.split_once('.') {
                Some((category, subject))
                    if subject.len() == 2 && subject.bytes().all(|c| c.is_ascii_uppercase()) =>
                {
                    category
                }
                Some(_) => return None,
                None => archive,
            };
            (&base[..4], &base[4..], format!("{archive}/{name}"))
        }
        _ => return None,
    };
    if month.len() != 4
        || !digits(month)
        || !date_part(&month[2..], 12)
        || !digits(seq)
        || seq.bytes().all(|b| b == b'0')
    {
        return None;
    }
    Some(site.link(
        &id,
        format!("{host}/{locale}{view}/{id}{ext}"),
        format!("/{alias}/{locale}{short}{id}{ext}"),
    ))
}

pub fn doi_path(doi: &str) -> Option<String> {
    let (prefix, suffix) = doi.strip_prefix("10.")?.split_once('/')?;
    if !(4..=9).contains(&prefix.len())
        || !digits(prefix)
        || !handle(suffix, 512, "-_./:;()+~")
        || suffix.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return None;
    }
    Some(utf8_percent_encode(doi, PATH).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{destination, fixture};

    #[test]
    fn article_views_and_fragments_round_trip() {
        for row in [
            "arxiv.org/abs/1706.03762?utm_source=abc | /arxiv/1706.03762 | arxiv.org/abs/1706.03762",
            "export.arxiv.org/pdf/0706.0001v2.pdf#page=42 | /arxiv/pdf/0706.0001v2?page=42 | arxiv.org/pdf/0706.0001v2#page=42",
            "/html/2402.00001v1#S2.SS1 | /arxiv/html/2402.00001v1?section=S2.SS1 | arxiv.org/html/2402.00001v1#S2.SS1",
            "/pdf/hep-th/9901001 | /arxiv/pdf/hep-th/9901001 | arxiv.org/pdf/hep-th/9901001",
            "arxiv.org/abs/math.GT/0309136v1 | /arxiv/math/0309136v1 | arxiv.org/abs/math/0309136v1",
            "www.alphaxiv.org/abs/2601.22040#overview | /alpha/2601.22040?section=overview | www.alphaxiv.org/abs/2601.22040#overview",
            "/overview/2601.22040 | /alpha/overview/2601.22040 | www.alphaxiv.org/overview/2601.22040",
            "alphaxiv.org/de/abs/2601.22040.md | /alpha/de/2601.22040.md | www.alphaxiv.org/de/abs/2601.22040.md",
            "alphaxiv.org/pdf/2601.22040v3 | /alpha/pdf/2601.22040v3 | www.alphaxiv.org/pdf/2601.22040v3",
            "www.alphaxiv.org/abs/2612.video-review-v2?ref=x | /alpha/2612.video-review-v2 | www.alphaxiv.org/abs/2612.video-review-v2",
            "alphaxiv.org/abs/2612.video-review-v2.pdf#page=5 | /alpha/2612.video-review-v2.pdf?page=5 | www.alphaxiv.org/abs/2612.video-review-v2.pdf#page=5",
            "alphaxiv.org/es/overview/2611.3d-scenes | /alpha/es/overview/2611.3d-scenes | www.alphaxiv.org/es/overview/2611.3d-scenes",
            "pubmed.ncbi.nlm.nih.gov/31452104/?utm_medium=feed#abstract | /pubmed/31452104?section=abstract | pubmed.ncbi.nlm.nih.gov/31452104/#abstract",
            "www.ncbi.nlm.nih.gov/pubmed/123 | /pubmed/123 | pubmed.ncbi.nlm.nih.gov/123/",
            "www.ncbi.nlm.nih.gov/pmc/articles/pmc1234/ | /pmc/PMC1234 | pmc.ncbi.nlm.nih.gov/articles/PMC1234/",
            "doi.org/10.1000%2FABC.01%2Fxyz | /doi/10.1000/ABC.01/xyz | doi.org/10.1000/ABC.01/xyz",
            "dx.doi.org/10.1016/S0140-6736(20)32515-1 | /doi/10.1016/S0140-6736%2820%2932515-1 | doi.org/10.1016/S0140-6736%2820%2932515-1",
            "www.biorxiv.org/content/10.1101/000001v3.full.pdf#page=2 | /biorxiv/10.1101/000001v3.full.pdf?page=2 | www.biorxiv.org/content/10.1101/000001v3.full.pdf#page=2",
            "biorxiv.org/content/10.1101/000001v3.supplementary-material | /biorxiv/10.1101/000001v3.supplementary-material | www.biorxiv.org/content/10.1101/000001v3.supplementary-material",
            "medrxiv.org/content/10.1101/000001v3.article-metrics | /medrxiv/10.1101/000001v3.article-metrics | www.medrxiv.org/content/10.1101/000001v3.article-metrics",
            "medrxiv.org/content/10.64898/2026.01.01.12345678v2.full | /medrxiv/10.64898/2026.01.01.12345678v2.full | www.medrxiv.org/content/10.64898/2026.01.01.12345678v2.full",
            "archive.org/details/Book_ID/page/n3/mode/2up | /archive/Book_ID/page/n3/mode/2up | archive.org/details/Book_ID/page/n3/mode/2up",
            "openreview.net/forum?id=hjYmsV6nXZ&noteId=7gJrNDYNSs&ref=home | /openreview/hjYmsV6nXZ?noteId=7gJrNDYNSs | openreview.net/forum?id=hjYmsV6nXZ&noteId=7gJrNDYNSs",
            "openreview.net/pdf?id=hjYmsV6nXZ#page=1 | /openreview/pdf/hjYmsV6nXZ?page=1 | openreview.net/pdf?id=hjYmsV6nXZ#page=1",
        ] {
            let [input, path, target] = fixture(row);
            let original = format!("https://{target}");
            let link = Link::parse(input).unwrap_or_else(|| panic!("{input}"));
            assert_eq!(link.share_path, path);
            assert_eq!(link.original, original);
            assert_eq!(
                destination(path, "mobile").as_deref(),
                Some(original.as_str())
            );
            for url in [path, original.as_str()] {
                let restored = Link::parse(url).unwrap_or_else(|| panic!("{url}"));
                assert_eq!(restored.post, link.post);
                assert_eq!(restored.share_path, path);
                assert_eq!(restored.original, original);
            }
        }
    }

    #[test]
    fn caches_follow_the_work_and_selected_version() {
        for row in [
            "/arxiv/1706.03762v1 | /sv,de/arxiv/pdf/1706.03762v1?page=8 | 1706.03762v1",
            "/alpha/2601.22040 | /sv,de/alpha/overview/2601.22040 | 2601.22040",
            "/alpha/2612.video-review-v2 | /sv,de/alpha/2612.video-review-v2.md | 2612.video-review-v2",
            "/doi/10.1000/a%28b%29 | /sv,de/doi/10.1000/a(b) | 10.1000/a(b)",
            "/pmc/123 | /sv,de/pmc/PMC123 | PMC123",
            "/biorxiv/10.1101/123456v2 | /sv,de/biorxiv/10.1101/123456v2.full.pdf | 10.1101/123456v2",
            "/openreview/a_bC | /sv,de/openreview/pdf/a_bC | a_bC",
            "/archive/B | /sv,de/archive/B/page/2 | B",
        ] {
            let [one, two, key] = fixture(row);
            let link = Link::parse(one).unwrap();
            let translated = Link::parse(two).unwrap();
            assert!(translated.share_path.starts_with("/sv,de/"));
            assert_eq!(translated.post, link.post);
            assert!(matches!(link.post, Post::Research(_, ref id) if id == key));
        }
        assert_ne!(
            Link::parse("/arxiv/1706.03762").unwrap().post,
            Link::parse("/arxiv/1706.03762v1").unwrap().post
        );
        assert!(matches!(
            Link::parse("/arxiv/status/20").unwrap().post,
            Post::X(_)
        ));
    }

    #[test]
    fn rejects_non_articles_and_unsafe_ids() {
        for input in [
            "arxiv.org/list/cs.AI/recent",
            "arxiv.org/abs/2401.00001v0",
            "arxiv.org/abs/2413.12345",
            "/arxiv/0901.00001",
            "/arxiv/1901.1234",
            "/arxiv/../0001001",
            "/arxiv/pdf/1706.03762.pdf/extra",
            "https://alphaxiv.org.example/abs/2601.22040",
            "https://alpha/2601.22040",
            "alphaxiv.org/abs/../1706.03762",
            "arxiv.org/abs/2612.video-review",
            "/alpha/2613.video-review",
            "/alpha/2612.12345v0",
            "/alpha/2612.review--notes",
            "/alpha/2612.-review",
            "/alpha/2612.review-",
            "/alpha/2612.review%2Fother",
            "/alpha/2612.review.other",
            "pubmed.ncbi.nlm.nih.gov/?term=abc",
            "pubmed.ncbi.nlm.nih.gov/0",
            "/pubmed/+123",
            "/pmc/PMC123/a",
            "doi.org/10.12/xyz",
            "doi.org/10.1000/",
            "doi.org/10.1000/foo%2F..%2Fbar",
            "/doi/10.1000/x%23z",
            "/doi/10.1000/%252F",
            "/doi/10.1000/%0a",
            "/doi/10.1000/x%3fy",
            "/doi/10.1000/%ff",
            "/biorxiv/10.1234/123456",
            "/medrxiv/10.1101/2025.02.32.12345678",
            "/biorxiv/10.1101/123456v1x",
            "/archive/..",
            "archive.org/details/example/private",
            "openreview.net/forum?id=evil%2Fslug",
            "openreview.net/profile?id=abc",
            "/openreview/pdf/abc/def",
        ] {
            assert!(Link::parse(input).is_none(), "{input}");
        }
    }
}
