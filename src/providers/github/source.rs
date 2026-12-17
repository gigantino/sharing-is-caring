use super::{Client, Code, Details, Media, Preview, Result, Value, decoded, excerpt, http, url};

const FILE_LIMIT: usize = 128 * 1024;

pub(super) async fn file(client: &Client, repo: &str, arg: &str) -> Result<Preview> {
    let (reference, name) = arg.split_once('/').ok_or("missing filename")?;
    let raw = url(format!("https://raw.githubusercontent.com/{repo}/{arg}"))?;
    let mut details = Details::new(repo, reference_label(reference));
    let name = filename(&decoded(name));
    let ext = name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let image = matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif"
    );
    // One extra byte tells us if the last line and the file length are known.
    let media = image
        .then(|| Media::new(raw.as_str(), &["raw.githubusercontent.com"]))
        .flatten();
    let bytes = http::prefix(client, raw, if image { 16 } else { FILE_LIMIT + 1 }).await?;
    if let Some(mut item) = media {
        if !(bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || bytes.starts_with(b"\xff\xd8\xff")
            || bytes.starts_with(b"GIF8")
            || bytes.get(8..12) == Some(b"WEBP")
            || bytes.get(4..12) == Some(b"ftypavif"))
        {
            return Ok(details.finish(&name, "Image unavailable", &Value::Null, &Value::Null));
        }
        let mut post = details.finish(&name, "", &Value::Null, &Value::Null);
        item.alt = name;
        post.media.push(item);
        return Ok(post);
    }
    let code = source(bytes, false);
    let fallback = if code.is_none() { "Binary file" } else { "" };
    details.code = code;
    Ok(details.finish(&name, fallback, &Value::Null, &Value::Null))
}

fn reference_label(reference: &str) -> String {
    if reference.len() == 40 && reference.bytes().all(|c| c.is_ascii_hexdigit()) {
        reference[..7].to_owned()
    } else {
        decoded(reference)
    }
}

// Keep the extension and the useful end of a long path in small cards.
pub(super) fn filename(name: &str) -> String {
    if name.len() <= 100 {
        return name.to_owned();
    }
    let tail = &name[name.ceil_char_boundary(name.len() - 96)..];
    if let Some((_, rest)) = tail.split_once('/') {
        format!("…/{rest}")
    } else {
        format!("…{tail}")
    }
}

fn source(mut bytes: Vec<u8>, truncated: bool) -> Option<Code> {
    if bytes.contains(&0) || bytes.starts_with(b"version https://git-lfs.github.com/spec/") {
        return None;
    }
    let complete = !truncated && bytes.len() <= FILE_LIMIT;
    if !complete {
        bytes.truncate(FILE_LIMIT);
        if let Some(i) = bytes.iter().rposition(|b| *b == b'\n') {
            bytes.truncate(i + 1);
        } else if let Err(e) = std::str::from_utf8(&bytes) {
            if e.error_len().is_some() {
                return None;
            }
            bytes.truncate(e.valid_up_to());
        }
    }
    let mut text = String::from_utf8(bytes).ok()?;
    if text.starts_with('\u{feff}') {
        text.drain(..3);
    }
    // Count once on a miss. Different line ranges reuse this cached source.
    let total = complete.then(|| text.lines().count());
    Some(Code::Source { text, total })
}

pub(super) fn gist(data: &Value, user: &str, anchor: &str) -> Option<Preview> {
    if data["public"] != true || !data["owner"]["login"].as_str()?.eq_ignore_ascii_case(user) {
        return None;
    }
    let files = data["files"].as_object()?;
    let (name, file) = if anchor.is_empty() {
        files.iter().find(|(_, f)| f["content"].is_string())?
    } else {
        let slug = anchor.strip_prefix("file-")?;
        files
            .iter()
            .find(|(name, _)| name.to_lowercase().replace(['.', ' '], "-") == slug)?
    };
    let mut details = Details::new(user, "Gist");
    let text = file["content"].as_str()?;
    let len = text.floor_char_boundary(FILE_LIMIT + 1);
    details.code = source(
        text.as_bytes()[..len].to_vec(),
        len < text.len() || file["truncated"] == true,
    );
    let mut post = details.finish(
        &filename(name),
        data["description"].as_str().unwrap_or_default(),
        &Value::Null,
        &data["updated_at"],
    );
    post.text = excerpt(&post.text, 160, 1);
    Some(post)
}

pub(super) fn directory(data: &Value, repo: &str, arg: &str) -> Option<Preview> {
    let entries = data.as_array().or_else(|| data["items"].as_array())?;
    let count = data["totalCount"].as_u64().unwrap_or(entries.len() as u64);
    let (reference, name) = arg.split_once('/').unwrap_or((arg, ""));
    let mut details = Details::new(repo, reference_label(reference));
    let mut listing = Vec::new();
    for entry in entries.iter().take(12) {
        let mut item = excerpt(entry["name"].as_str()?, 90, 1);
        if entry["type"] == "dir" || entry["contentType"] == "directory" {
            item.push('/');
        }
        listing.push(item);
    }
    if data.is_array() && entries.len() == 1000 {
        details.facts.push("1,000+ entries".into());
    } else {
        details.facts.push(format!(
            "{} {}",
            count,
            if count == 1 { "entry" } else { "entries" }
        ));
    }
    details.code = Some(Code::Directory(listing.join("\n")));
    let title = if name.is_empty() {
        repo.to_owned()
    } else {
        format!("{}/", decoded(name))
    };
    Some(details.finish(&title, "", &Value::Null, &Value::Null))
}
