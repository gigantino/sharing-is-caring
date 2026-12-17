use super::{Client, Code, Details, GitHub, Preview, Result, Value, excerpt, http, url};
use sha2::{Digest, Sha256};

// One bounded diff contains the changes, without separate requests for
// each file. Comparisons also have this option when the API is unavailable.
pub(super) async fn unified(
    client: &Client,
    kind: GitHub,
    repo: &str,
    id: &str,
    change: Option<&str>,
) -> Result<Preview> {
    let limit = 128 * 1024 + 1;
    let bytes = if kind == GitHub::Compare {
        let endpoint = url(format!("https://github.com/{repo}/compare/{id}.diff"))?;
        http::github_page(client, endpoint, limit).await?
    } else {
        let endpoint = url(format!(
            "https://patch-diff.githubusercontent.com/raw/{repo}/pull/{id}.diff"
        ))?;
        match http::prefix(client, endpoint, limit).await {
            Ok(bytes) => bytes,
            // A plain PR can already be here because the API was busy.
            // Only a direct Files link should try the API for its diff.
            Err(_) if kind == GitHub::Files => {
                let api = url(format!("https://api.github.com/repos/{repo}/pulls/{id}"))?;
                http::github_diff(client, api, limit).await?
            }
            Err(reason) => return Err(reason),
        }
    };
    let data = String::from_utf8_lossy(&bytes);
    let data = data.strip_prefix("diff --git ").ok_or("missing diff")?;
    let mut files = data.split("\ndiff --git ").take(128).peekable();
    while let Some(file) = files.next() {
        let header = file.lines().next().unwrap_or_default();
        let Some((_, name)) = header.split_once(" b/") else {
            continue;
        };
        let Some(target) = target(name, change) else {
            continue;
        };
        let Some(start) = file.find("\n@@ ") else {
            continue;
        };
        let patch = &file[start + 1..];
        if kind == GitHub::Compare {
            let code = named_hunk(name, patch, target).ok_or("missing selected line")?;
            return super::compare(repo, id, &Value::Null, Some(code)).ok_or("missing comparison");
        }
        let suffix = if kind == GitHub::Files {
            " · Files"
        } else {
            ""
        };
        let mut details = Details::new(repo, format!("Pull request #{id}{suffix}"));
        if bytes.len() <= 128 * 1024 || files.peek().is_some() {
            let (mut added, mut removed) = (0, 0);
            for line in patch.lines() {
                if line.starts_with('+') {
                    added += 1;
                }
                if line.starts_with('-') {
                    removed += 1;
                }
            }
            details.changes = Some([added, removed]);
        }
        let (text, start) = hunk(patch, target).ok_or("missing selected line")?;
        details.code = Some(Code::Patch {
            path: location(target),
            text,
            start: Some(start),
        });
        return Ok(details.finish(
            &super::source::filename(name),
            "",
            &Value::Null,
            &Value::Null,
        ));
    }
    Err("no matching change in diff")
}

pub(super) fn patch(files: &Value, change: Option<&str>) -> Option<Code> {
    files.as_array()?.iter().take(128).find_map(|file| {
        let name = file["filename"].as_str()?;
        let target = target(name, change)?;
        named_hunk(name, file["patch"].as_str()?, target)
    })
}

pub(super) fn named_hunk(name: &str, patch: &str, target: &str) -> Option<Code> {
    let mut path = excerpt(name, 150, 1);
    let (text, start) = hunk(patch, target)?;
    if !target.is_empty() {
        path.push_str(" · ");
        path.push_str(&location(target));
    }
    Some(Code::Patch {
        path,
        text,
        start: Some(start),
    })
}

// GitHub's #diff-<SHA256(filename)>R123 anchors identify a file and,
// optionally, the line on the original (L) or new (R) side of the change.
fn target<'a>(name: &str, change: Option<&'a str>) -> Option<&'a str> {
    let Some(change) = change else {
        return Some("");
    };
    let (hash, line) = change.split_at_checked(64)?;
    let digest = Sha256::digest(name.as_bytes());
    for (i, byte) in digest.iter().enumerate() {
        if u8::from_str_radix(hash.get(i * 2..i * 2 + 2)?, 16).ok()? != *byte {
            return None;
        }
    }
    Some(line)
}

fn location(target: &str) -> String {
    if target.is_empty() {
        return String::new();
    }
    let line = target.split('-').next().unwrap_or(target);
    let side = if line.starts_with('L') {
        "Original line"
    } else {
        "Line"
    };
    format!("{side} {}", line.get(1..).unwrap_or_default())
}

pub(super) fn review(diff: &str) -> String {
    // A review hunk ends on the commented line.
    let mut tail: Vec<_> = diff
        .lines()
        .rev()
        .take_while(|line| !line.starts_with("@@"))
        .take(8)
        .collect();
    tail.reverse();
    tail.join("\n")
}

fn hunk(diff: &str, target: &str) -> Option<(String, [u32; 2])> {
    let line = target.split('-').next().unwrap_or(target);
    let old = line.starts_with('L');
    let position = if target.is_empty() {
        None
    } else {
        Some(line.strip_prefix(['R', 'L'])?.parse::<u32>().ok()?)
    };
    let mut lines = diff.lines();
    let mut before = "";
    let mut at = [0u32; 2];
    let mut previous = at;
    while let Some(line) = lines.next() {
        if line.starts_with("@@") {
            before = "";
            let mut fields = line.split_whitespace().skip(1);
            for n in &mut at {
                *n = fields.next()?.get(1..)?.split(',').next()?.parse().ok()?;
            }
            continue;
        }
        let add = line.starts_with('+');
        let del = line.starts_with('-');
        let here = at;
        if !line.starts_with('\\') {
            at[0] = at[0].checked_add(u32::from(!add))?;
            at[1] = at[1].checked_add(u32::from(!del))?;
        }
        let matches = if let Some(want) = position {
            !(if old { add } else { del })
                && !line.starts_with('\\')
                && here[usize::from(!old)] == want
        } else {
            add || del
        };
        if matches {
            let mut shown = vec![];
            let include_previous = !before.trim().is_empty();
            if include_previous {
                shown.push(before);
            }
            shown.push(line);
            for next in lines.take(9) {
                if next.starts_with("@@") {
                    break;
                }
                shown.push(next);
                if next.starts_with(' ') {
                    break;
                }
            }
            return Some((
                shown.join("\n"),
                if include_previous { previous } else { here },
            ));
        }
        previous = here;
        before = line;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_selection_tracks_old_and_new_lines_across_hunks() {
        let diff = "@@ -1 +1,2 @@\n-removed\n+kept\n+added\n@@ -13,1 +14,1 @@\n-before\n+after\n";
        assert_eq!(
            hunk(diff, "").unwrap(),
            ("-removed\n+kept\n+added".into(), [1, 1])
        );
        assert_eq!(
            hunk(diff, "L13").unwrap(),
            ("-before\n+after".into(), [13, 14])
        );
        assert_eq!(
            hunk(diff, "R14").unwrap(),
            ("-before\n+after".into(), [13, 14])
        );
        assert_eq!(hunk(diff, "R13"), None);
        assert_eq!(hunk(diff, "broken"), None);
        assert_eq!(review(diff), "-before\n+after");
        let anchor = "4795b2bc8a2ac82f7c16985975dffe52bb4435555755f321f9ab7d76f5b48807R1408";
        assert_eq!(
            target(
                "packages/react-reconciler/src/ReactFiberScheduler.js",
                Some(anchor)
            ),
            Some("R1408")
        );
        assert_eq!(target("unrelated.js", Some(anchor)), None);
    }
}
