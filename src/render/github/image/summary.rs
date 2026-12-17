use super::super::canvas::*;
use super::{
    Code, Details, FOOTER, GitHub, HEADER, PAD, Preview, State, changes, file_header, repo,
    right_edge, theme,
};

const ART_GAP: i32 = 6;
const TEXT_WIDTH: i32 = right_edge(0) - PAD;

fn wrap(text: &str, style: Style, width: i32, max: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0;
    for word in text.split_whitespace() {
        let w = style.width(word);
        if !line.is_empty() && used + w > width {
            if lines.len() + 1 == max {
                line.push('…');
                break;
            }
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        used += w + style.width(" ");
    }
    if !line.is_empty() {
        lines.push(line);
    }
    // Balance neighbouring lines without shrinking the text or leaving
    // a single short word on the last line. Measure each moved word once.
    if lines.len() > 1 && !lines.last().unwrap().ends_with('…') {
        let space = style.width(" ");
        for i in (1..lines.len()).rev() {
            let (before, after) = lines.split_at_mut(i);
            let (a, b) = (&mut before[i - 1], &mut after[0]);
            let (mut left, mut right) = (style.width(a), style.width(b));
            while let Some((prefix, word)) = a.rsplit_once(' ') {
                let w = style.width(word) + space;
                if right + w > width || left - w <= right {
                    break;
                }
                b.insert(0, ' ');
                b.insert_str(0, word);
                a.truncate(prefix.len());
                left -= w;
                right += w;
            }
        }
    }
    for s in &mut lines {
        *s = style.fit(s, width, false);
    }
    lines
}

fn badge(kind: GitHub, details: &Details, anchor: &str, title: &str) -> (Icon, &'static str) {
    if anchor.starts_with("pullrequestreview-") {
        let icon = if title == "Approved" {
            Icon::Approved
        } else {
            Icon::Comment
        };
        return (icon, "Review");
    }
    if anchor.starts_with("issuecomment-") {
        return (Icon::Comment, "Reply");
    }
    if let Some(state) = &details.state {
        let icon = match state {
            State::Open if kind == GitHub::Pull => Icon::Pull,
            State::Open => Icon::Issue,
            State::Draft => Icon::Draft,
            State::Completed => Icon::Completed,
            State::Closed if kind == GitHub::Issue => Icon::Issue,
            State::Closed => Icon::Closed,
            State::Merged => Icon::Merge,
        };
        return (icon, state.label());
    }
    match kind {
        GitHub::Profile => (Icon::Person, "Profile"),
        GitHub::Repository => (Icon::Repo, "Repository"),
        GitHub::Discussion => (Icon::Discussion, "Discussion"),
        GitHub::Release => (Icon::Tag, "Release"),
        GitHub::Compare => (Icon::Compare, "Compare"),
        GitHub::Commit => (Icon::Commit, "Commit"),
        GitHub::Issue => (Icon::Issue, "Issue"),
        GitHub::Pull => (Icon::Pull, "Pull request"),
        _ => (Icon::Code, "Code"),
    }
}

// Keep the full width for long titles, branch names and bios. Artwork is
// optional and never replaces or obscures text.
fn illustrate(
    c: &mut Canvas,
    kind: GitHub,
    details: &Details,
    icon: Icon,
    bottom: i32,
    right: i32,
) {
    let left = right_edge(c.height) - ART_WIDTH;
    if right + ART_GAP > left {
        return;
    }
    let top = (bottom + 108 - ART_HEIGHT) / 2;
    let layer: &[u8] = match kind {
        GitHub::Repository => include_bytes!("../art/repo.deflate"),
        GitHub::Profile => include_bytes!("../art/profile.deflate"),
        GitHub::Release => include_bytes!("../art/release.deflate"),
        GitHub::Pull if matches!(details.state, Some(State::Merged)) => {
            include_bytes!("../art/merge.deflate")
        }
        GitHub::Pull if details.state.is_some() => include_bytes!("../art/pull.deflate"),
        GitHub::Issue | GitHub::Discussion | GitHub::Pull => {
            c.illustration(left, top, include_bytes!("../art/conversation.deflate"));
            match icon {
                Icon::Issue | Icon::Completed | Icon::Approved => {
                    c.icon(left + 133, top + 94, 60, ACCENT, icon)
                }
                _ => {
                    for dx in [-26, 0, 26] {
                        c.dot(left + 163 + dx, top + 94, 7, ACCENT);
                    }
                }
            }
            return;
        }
        _ => return,
    };
    c.illustration(left, top, layer);
}

fn facts(c: &mut Canvas, details: &Details) {
    let y = c.height - FOOTER / 2;
    let mut x = PAD;
    if let Some(delta) = details.changes {
        x = changes(c, x, y, delta);
    }
    for fact in &details.facts {
        let (icon, ink) = match fact.split_once(' ').map(|(_, unit)| unit) {
            Some("file" | "files") => (Icon::File, LIGHT),
            Some("commit" | "commits") => (Icon::Commit, LIGHT),
            Some("comment" | "comments") => (Icon::Comment, LIGHT),
            Some("star" | "stars") => (Icon::Star, GOLD),
            Some("fork" | "forks") => (Icon::Fork, LIGHT),
            Some("public repo" | "public repos") => (Icon::Repo, LIGHT),
            Some("follower" | "followers") => (Icon::People, LIGHT),
            Some("entry" | "entries") => (Icon::Folder, LIGHT),
            Some("asset" | "assets") => (Icon::File, LIGHT),
            _ => (Icon::Tag, ACCENT),
        };
        let label = sans(29, LIGHT);
        let gap = if x == PAD { 0 } else { 72 };
        let room = right_edge(c.height) - x - gap - 46;
        if room < 86 {
            break;
        }
        if gap > 0 {
            c.rect(x + 35, y - 16, 2, 32, RULE);
        }
        x += gap;
        c.icon(x, y, 30, ink, icon);
        x = c.text(x + 46, y, label, &label.fit(fact, room, false));
    }
}

fn directory(post: &Preview, details: &Details, text: &str) -> Canvas {
    let count = text.lines().count();
    let columns = if count > 6 { 2 } else { 1 };
    let rows = count.div_ceil(columns).max(1);
    let mut c = Canvas::new(HEADER + FOOTER + 60 + rows as i32 * 68, 0x7dbaff);
    file_header(&mut c, details, &post.title, false, None);
    let width = (right_edge(c.height) - PAD) / columns as i32;
    for (i, file) in text.lines().enumerate() {
        let x = PAD + (i / rows) as i32 * width;
        let y = HEADER + 64 + (i % rows) as i32 * 68;
        let folder = file.ends_with('/');
        let icon = if folder { Icon::Folder } else { Icon::CodeFile };
        let label = mono(32, WHITE);
        c.icon(x, y, 38, if folder { BLUE } else { GREY }, icon);
        c.text(x + 60, y, label, &label.fit(file, width - 82, true));
    }
    c.rect(0, c.height - FOOTER, WIDTH, 2, RULE);
    facts(&mut c, details);
    c
}

pub(super) fn draw(kind: GitHub, post: &Preview, details: &Details, anchor: &str) -> Canvas {
    if let Some(Code::Directory(text)) = &details.code {
        return directory(post, details, text);
    }
    let repository = kind == GitHub::Repository;
    let (icon, badge) = badge(kind, details, anchor, &post.title);
    let color = theme(kind, details, &post.title);
    let (owner, title) = if repository {
        post.title
            .split_once('/')
            .unwrap_or(("GitHub", &post.title))
    } else {
        (
            if details.repo.is_empty() {
                "GitHub"
            } else {
                details.repo.as_str()
            },
            post.title.as_str(),
        )
    };
    let name = sans(
        if repository {
            80
        } else if title.chars().count() > 40 {
            56
        } else {
            64
        },
        WHITE,
    );
    let mut heading = wrap(title, name, TEXT_WIDTH, 3);
    if heading.len() == 1
        && name.width(title) > TEXT_WIDTH - ART_WIDTH - ART_GAP
        && title.contains(' ')
    {
        let short = wrap(title, name, TEXT_WIDTH - ART_WIDTH - ART_GAP, 2);
        if short.len() == 2 && short.join(" ") == title {
            heading = short;
        }
    }
    let mut y = 185 + name.px / 3;
    let line = name.px + 11;
    let heading_end = y + (heading.len() as i32 - 1) * line;
    let branch = details.branches.as_ref();
    let text_style = sans(34, LIGHT);
    let body = if matches!(kind, GitHub::Repository | GitHub::Profile) {
        wrap(&post.text, text_style, TEXT_WIDTH, 3)
    } else {
        vec![]
    };
    let has_footer = details.changes.is_some() || !details.facts.is_empty();
    let content_end = heading_end
        + name.px / 2
        + if post.handle.is_some() { 64 } else { 0 }
        + if branch.is_some() {
            106
        } else if body.is_empty() {
            0
        } else {
            24 + body.len() as i32 * 50
        };
    let height = (content_end + 60).max(396) + if has_footer { FOOTER } else { 0 };
    let mut c = Canvas::new(height, color);
    c.glow(820, height.min(420));
    let label = sans(30, ACCENT);
    let w = label.width(badge) + 106;
    let left = right_edge(height) - w;
    c.round(left, 40, w, 68, 34, TINT);
    c.icon(left + 26, 74, 34, ACCENT, icon);
    c.text(left + 76, 74, label, badge);
    let context = match details.context.as_str() {
        "GitHub" | "Release" | "Compare" | "Commit" => "",
        context => context,
    };
    let caption = sans(31, GREY);
    let context = caption.fit(context, 420, false);
    let x = repo(&mut c, owner, 74, left - PAD - 95 - caption.width(&context));
    if !context.is_empty() {
        c.text(x + 24, 74, caption, &format!("·  {context}"));
    }
    let mut right = PAD;
    for row in &heading {
        right = right.max(c.text(PAD, y, name, row));
        y += line;
    }
    let mut lower = heading_end + name.px / 2;
    if let Some(handle) = &post.handle {
        let label = sans(33, GREY);
        lower += 62;
        c.icon(PAD, lower, 32, GREY, Icon::Person);
        let x = c.text(
            PAD + 47,
            lower,
            label,
            &label.fit(handle, TEXT_WIDTH - 48, false),
        );
        right = right.max(x);
        if let Some(time) = post
            .published
            .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
        {
            use chrono::Datelike;
            let date = format!(
                "  ·  {} {} {}",
                time.day(),
                [
                    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
                    "Dec"
                ][time.month0() as usize],
                time.year()
            );
            if label.width(&date) + x <= right_edge(height) {
                right = right.max(c.text(x, lower, label, &date));
            }
        }
    }
    if let Some([base, head]) = branch {
        let y = lower + 88;
        let name = mono(29, ACCENT);
        let base = name.fit(base, 420, true);
        let head = name.fit(head, TEXT_WIDTH - 152 - name.width(&base), true);
        c.icon(PAD, y, 32, ACCENT, Icon::Branch);
        let end = c.text(PAD + 46, y, name, &base);
        c.icon(end + 24, y, 34, GREY, Icon::ArrowLeft);
        right = right.max(c.text(end + 82, y, mono(29, LIGHT), &head));
    } else {
        for (i, s) in body.iter().enumerate() {
            right = right.max(c.text(PAD, lower + 79 + 50 * i as i32, text_style, s));
        }
    }
    illustrate(
        &mut c,
        kind,
        details,
        icon,
        height - if has_footer { FOOTER } else { 0 },
        right,
    );
    if has_footer {
        c.rect(0, height - FOOTER, WIDTH, 2, RULE);
        facts(&mut c, details);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_line_titles_keep_their_words_and_balance_the_last_line() {
        let title = "Avoid redundant logic when reconciling multiple sibling fibers on the critical path (#438661)";
        let style = sans(56, WHITE);
        let width = TEXT_WIDTH;
        let lines = wrap(title, style, width, 3);
        assert_eq!(lines.join(" "), title);
        assert!(lines.iter().all(|line| style.width(line) <= width));
        assert!(lines.last().unwrap().contains(' '));
    }
}
