use super::super::{canvas::*, code, highlight};
use super::{
    Code, Details, FOOTER, GitHub, HEADER, PAD, Preview, Snippet, changes, file_header, right_edge,
    theme,
};

// A miniature of this file, centred on the shared selection.
pub(super) fn minimap(c: &mut Canvas, room: i32, text: &str, snippet: &Snippet) {
    if room < 270 {
        return;
    }
    let width = (room - PAD).min(392);
    let left = right_edge(c.height) - width;
    let count = snippet.text.split('\n').count();
    let start = snippet
        .first
        .saturating_sub((17usize.saturating_sub(count)) / 2)
        .max(1);
    let from = snippet.first - start;
    let rows: Vec<_> = snippet.nearby(text, from).take(17).collect();
    let top = (HEADER - rows.len() as i32 * 8) / 2;
    let span = count.min(rows.len().saturating_sub(from)) as i32 * 8;
    let y = top + from as i32 * 8;
    c.round(left, y, width, span, 4, ACCENT - 13);
    c.round(left, y, 4, span, 2, ACCENT);
    for (i, (_, s)) in rows.into_iter().enumerate() {
        let focused = (from..from + count).contains(&i);
        let y = top + 2 + i as i32 * 8;
        let opacity = if focused { 10 } else { 5 };
        let color = if focused { ACCENT } else { GREY };
        let line = &s[..s.floor_char_boundary(92)];
        let cells = highlight::line(line, snippet.syntax);
        let mut x = left + 18;
        let end = right_edge(c.height) - 10;
        for chunk in cells.chunk_by(|a, b| a.1 == b.1 && (a.0 == ' ') == (b.0 == ' ')) {
            let w = (chunk.len() as i32 * 4).min(end - x);
            if chunk[0].0 != ' ' {
                let ink = if focused && chunk[0].1 != WHITE {
                    chunk[0].1
                } else {
                    color
                };
                c.rect(x, y, w - 1, 4, ink - 15 + opacity);
            }
            x += w;
            if x >= end {
                break;
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Code,
    Selected,
    Context,
    Add,
    Delete,
}

struct Row {
    number: Option<usize>,
    kind: Line,
    cells: Vec<(char, Ink)>,
}

fn source_rows(details: &Details, snippet: &Snippet, selected: bool) -> Option<Vec<Row>> {
    let patch = matches!(&details.code, Some(Code::Patch { .. }));
    let mut lines = vec![];
    let lang = snippet.syntax;
    let mut push = |number, kind, line: &str| {
        lines.push(Row {
            number,
            kind,
            cells: highlight::line(line, lang),
        });
    };
    match details.code.as_ref()? {
        Code::Source { text, .. } => {
            let first = snippet.first;
            let len = snippet.text.split('\n').count();
            let context = if selected && len <= 6 { 2 } else { 0 };
            let mut nearby = snippet.nearby(text, context).peekable();
            let usable = |s: &str| s.len() <= 180 && mono(28, WHITE).supports(s);
            while let Some((number, s)) = nearby.next_if(|&(n, _)| n < first) {
                if usable(s) {
                    push(Some(number), Line::Context, s);
                }
            }
            let kind = if selected { Line::Selected } else { Line::Code };
            for (i, s) in snippet.text.split('\n').enumerate() {
                push(Some(first + i), kind, s);
            }
            for (number, s) in nearby.skip(len).take(context) {
                if usable(s) {
                    push(Some(number), Line::Context, s);
                }
            }
        }
        Code::Patch { start, .. } => {
            let [mut old, mut new] = start.unwrap_or_default().map(|n| n as usize);
            for s in snippet.text.lines() {
                let (kind, n, s) = if let Some(s) = s.strip_prefix('+') {
                    (Line::Add, new, s)
                } else if let Some(s) = s.strip_prefix('-') {
                    (Line::Delete, old, s)
                } else {
                    (Line::Code, new, s.strip_prefix(' ').unwrap_or(s))
                };
                push(start.map(|_| n), kind, s);
                old = old.saturating_add(usize::from(kind != Line::Add));
                new = new.saturating_add(usize::from(kind != Line::Delete));
            }
        }
        Code::Directory(_) => return None,
    }
    if patch {
        // Remove only indentation common to the entire hunk. Preserve the
        // nesting of every line and spend the saved columns on actual code.
        let indent = lines
            .iter()
            .map(|r| &r.cells)
            .filter_map(|row| row.iter().position(|&(c, _)| c != ' '))
            .min()
            .unwrap_or(0);
        for row in &mut lines {
            row.cells.drain(..indent.min(row.cells.len()));
        }
    }
    Some(lines)
}

fn reflow(lines: Vec<Row>, cols: usize) -> Vec<Row> {
    let mut rows = vec![];
    for mut line in lines {
        if line.kind == Line::Context && line.cells.len() > cols {
            line.cells.truncate(cols - 1);
            line.cells.push(('…', DIM));
        }
        let indent = line
            .cells
            .iter()
            .position(|&(c, _)| c != ' ')
            .unwrap_or(0)
            .min(8)
            + 2;
        for i in 0..3 {
            if line.cells.len() <= cols {
                rows.push(line);
                break;
            }
            if i == 2 {
                line.cells.truncate(cols - 1);
                line.cells.push(('…', GREY));
                rows.push(line);
                break;
            }
            let cut = line.cells[..cols]
                .iter()
                .rposition(|(c, _)| c.is_whitespace() || *c == ',')
                .filter(|&j| j >= cols / 4)
                .map_or(cols, |j| j + 1);
            let mut rest = vec![(' ', WHITE); indent];
            rest.extend(line.cells.drain(cut..));
            let kind = line.kind;
            rows.push(line);
            line = Row {
                number: None,
                kind,
                cells: rest,
            };
        }
    }
    rows
}

pub(super) fn draw(
    kind: GitHub,
    post: &Preview,
    details: &Details,
    snippet: &Snippet,
    selected: bool,
    anchor: &str,
) -> Option<Canvas> {
    let (patch, total_lines, file_size) = match details.code.as_ref()? {
        Code::Source { text, total } => (false, *total, total.map(|_| text.len())),
        Code::Patch { .. } => (true, None, None),
        Code::Directory(_) => return None,
    };
    let (name, loc) = if matches!(kind, GitHub::Commit | GitHub::Compare) {
        snippet
            .location
            .split_once(" · ")
            .unwrap_or((&snippet.location, ""))
    } else {
        (post.title.as_str(), snippet.location.as_str())
    };
    let target = anchor
        .strip_prefix("diff-")
        .and_then(|a| a.get(64..))
        .and_then(|s| {
            let first = s.split('-').next()?;
            Some((
                first.starts_with('L'),
                first.get(1..)?.parse::<usize>().ok()?,
            ))
        });
    let lines = source_rows(details, snippet, selected)?;
    let digits = lines
        .iter()
        .filter_map(|row| row.number)
        .max()
        .unwrap_or(0)
        .to_string()
        .len()
        .max(2) as i32;
    let gutter = 48 + digits * 17;
    let start = gutter + if patch { 70 } else { 30 };
    let min = if selected { 27 } else { 30 };
    // Wrapping and scaling can only make the image taller, so this is a
    // conservative width before we know the exact count of visual rows.
    let shortest = HEADER + FOOTER + 60 + lines.len() as i32 * (min * 3 / 2 + 3);
    let width = right_edge(shortest) - start;
    let longest = lines
        .iter()
        .filter(|r| r.kind != Line::Context)
        .map(|r| r.cells.len())
        .max()
        .unwrap_or(1)
        .max(1) as i32;
    let size = (min..=37)
        .rev()
        .find(|&px| mono(px, WHITE).cell() * longest <= width)
        .unwrap_or(min);
    let style = mono(size, WHITE);
    let cols = (width / style.cell()) as usize;
    let mut rows = reflow(lines, cols);
    let step = (size * 3 / 2) + 3;
    let max = (850 / step) as usize;
    let clipped = rows.len() > max;
    rows.truncate(max);
    let padding = if rows.len() < 4 { 68 } else { 30 };
    let height = HEADER + padding * 2 + step * rows.len() as i32 + FOOTER;
    let mut canvas = Canvas::new(height, theme(kind, details, &post.title));
    file_header(&mut canvas, details, name, patch, Some(snippet));
    for (i, row) in rows.iter().enumerate() {
        let top = HEADER + padding + i as i32 * step;
        let y = top + step / 2;
        let (ink, sign) = match row.kind {
            Line::Code | Line::Context => (DIM, ""),
            Line::Selected => (ACCENT, ""),
            Line::Add => (GREEN, "+"),
            Line::Delete => (RED, "−"),
        };
        if ink != DIM {
            canvas.rect(0, top, WIDTH, step, ink - 13);
            canvas.rect(0, top, 7, step, ink);
        }
        if let Some(n) = row.number {
            if target.is_some_and(|(old, number)| {
                number == n
                    && if old {
                        row.kind != Line::Add
                    } else {
                        row.kind != Line::Delete
                    }
            }) {
                canvas.dot(24, y, 6, WHITE);
            }
            let label = mono(25, ink);
            let num = n.to_string();
            canvas.text(gutter - label.width(&num), y, label, &num);
        }
        if !sign.is_empty() && (i == 0 || row.number.is_some() || rows[i - 1].kind != row.kind) {
            canvas.text(start - 45, y, mono(28, ink), sign);
        }
        let mut x = start;
        for chunk in row.cells.chunk_by(|a, b| a.1 == b.1) {
            let ink = if row.kind == Line::Context {
                DIM
            } else {
                chunk[0].1
            };
            let s: String = chunk.iter().map(|&(c, _)| c).collect();
            x = canvas.text(x, y, mono(size, ink), &s);
        }
    }
    canvas.rect(0, height - FOOTER, WIDTH, 2, RULE);
    let y = height - FOOTER / 2;
    let mut x = PAD;
    if patch {
        if let Some(delta) = details.changes {
            x = changes(&mut canvas, x, y, delta);
        }
        if kind == GitHub::Compare
            && let Some(commits) = details.facts.first()
        {
            if x != PAD {
                x += 38;
            }
            canvas.icon(x, y, 32, LIGHT, Icon::Commit);
            x = canvas.text(x + 45, y, sans(29, LIGHT), commits);
        }
    } else {
        if !snippet.language.is_empty() {
            if !canvas.language(x, y, snippet.language) {
                canvas.icon(x, y, 38, ACCENT, Icon::Code);
            }
            x = canvas.text(x + MARK + 16, y, sans(29, LIGHT), snippet.language);
        }
        if let Some(length) = file_size {
            let label = if length < 1024 {
                format!("{length} B")
            } else {
                format!("{:.1} KiB", length as f32 / 1024.)
            };
            if x != PAD {
                x = canvas.text(x, y, sans(29, DIM), "   ·   ");
            }
            x = canvas.text(x, y, sans(29, GREY), &label);
        }
    }
    let mut right = loc.to_owned();
    if patch && loc.is_empty() {
        right = code::syntax(name).1.to_owned();
    }
    if clipped || snippet.partial {
        right = if patch {
            "Diff excerpt".to_owned()
        } else {
            let last = rows
                .iter()
                .filter(|r| r.kind != Line::Context)
                .filter_map(|r| r.number)
                .next_back()
                .unwrap_or(snippet.first);
            format!("Lines {}–{}   ·   Excerpt", snippet.first, last)
        };
    }
    let label = sans(29, if selected { ACCENT } else { GREY });
    let right = label.fit(&right, right_edge(height) - x - 48, false);
    let end = right_edge(height) - label.width(&right);
    if patch && end - x > MARK + 48 {
        canvas.language(end - MARK - 16, y, code::syntax(name).1);
    }
    canvas.text(end, y, label, &right);
    if let Some(n) = total_lines.filter(|&n| n > 0)
        && end - x > 240
    {
        let mut left = (snippet.first - 1) * 180 / n;
        let len = (snippet.text.split('\n').count() * 180 / n).clamp(10, 180);
        left = left.min(180 - len);
        let pos = end - 214;
        canvas.round(pos, y - 5, 180, 10, 5, RULE);
        canvas.round(pos + left as i32, y - 5, len as i32, 10, 5, ACCENT);
    }
    Some(canvas)
}
