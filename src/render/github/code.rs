use crate::link::github::Lines;
use crate::providers::github::Code;
use crate::render::caption::encoded_len;

#[derive(Default)]
pub(super) struct Snippet {
    pub text: String,
    pub syntax: &'static str,
    pub language: &'static str,
    pub location: String,
    pub partial: bool,
    pub first: usize,
    start_byte: usize,
}

impl Snippet {
    // Both the editor and minimap need nearby lines. Walk back from the
    // selection instead of scanning a large file from line one each time.
    pub fn nearby<'a>(
        &self,
        text: &'a str,
        before: usize,
    ) -> impl Iterator<Item = (usize, &'a str)> {
        let start = text[..self.start_byte]
            .rmatch_indices('\n')
            .nth(before)
            .map_or(0, |(pos, _)| pos + 1);
        let number = self.first.saturating_sub(before).max(1);
        (number..).zip(text[start..].lines())
    }

    pub fn new(code: &Code, name: &str, selection: Option<Lines>, budget: usize) -> Self {
        match code {
            Code::Source { text, total } => {
                let (syntax, language) = syntax(name);
                let mut snippet = source(text, *total, selection, budget);
                snippet.syntax = syntax;
                snippet.language = language;
                snippet
            }
            Code::Patch { path, text, .. } => Self {
                text: clip(text, budget.min(1100)),
                syntax: "diff",
                location: path.to_owned(),
                ..Self::default()
            },
            Code::Directory(text) => Self {
                text: clip(text, budget.min(1100)),
                ..Self::default()
            },
        }
    }
}

fn clip(text: &str, budget: usize) -> String {
    let mut end = text.floor_char_boundary(text.len().min(budget));
    loop {
        let size = encoded_len(&text[..end]);
        if size <= budget {
            break;
        }
        end = text.floor_char_boundary(end * budget / size);
    }
    text[..end].to_owned()
}

// A leading copyright block can fill the whole preview. Inspect just the
// opening lines and leave explicit selections untouched.
fn opening_line(text: &str) -> usize {
    let mut license = false;
    for (i, line) in text.lines().take(48).enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if !["//", "/*", "*", "#", "--"]
            .iter()
            .any(|prefix| line.starts_with(prefix))
        {
            return if license { i + 1 } else { 1 };
        }
        license |= line.contains("Copyright") || line.contains("SPDX-License-Identifier:");
    }
    1
}

fn source(text: &str, total: Option<usize>, selection: Option<Lines>, mut room: usize) -> Snippet {
    let mut snippet = Snippet::default();
    let first = selection.map_or_else(|| opening_line(text), |s| s.first);
    snippet.first = first;
    let count = selection.map_or(12, |s| (s.last - s.first + 1).min(18));
    snippet.start_byte = if first == 1 {
        0
    } else {
        text.bytes()
            .enumerate()
            .filter(|&(_, b)| b == b'\n')
            .nth(first - 2)
            .map_or(text.len(), |(i, _)| i + 1)
    };
    let mut selected = text[snippet.start_byte..].lines().take(count).peekable();
    if selected.peek().is_none() {
        snippet.location = match total {
            Some(0) => "Empty file".into(),
            Some(_) => format!("Line {first} is beyond the end of this file"),
            None => format!("Open line {first} on GitHub"),
        };
        return snippet;
    }
    let mut lines = Vec::new();
    for line in selected {
        let size = encoded_len(&line[..line.floor_char_boundary(room.min(line.len()))]);
        if line.len() > room || size > room {
            if lines.is_empty() {
                snippet.text = clip(line, room);
                snippet.partial = true;
            }
            break;
        }
        room = room.saturating_sub(size + 2);
        lines.push(line);
    }
    if selection.is_none() {
        // Prefer a complete paragraph or function over the start of the next one.
        if total.is_none_or(|n| n >= first + lines.len())
            && let Some(stop) = lines.iter().rposition(|line| {
                let line = line.trim_end();
                line.is_empty() || matches!(line, "}" | "};" | "end")
            })
            && stop >= 6
        {
            lines.truncate(stop + 1);
        }
        while lines.last().is_some_and(|s| s.is_empty()) {
            lines.pop();
        }
    }
    let last = first + lines.len().saturating_sub(1);
    if !lines.is_empty() {
        snippet.text = lines.join("\n");
    }
    let mut location = if last == first {
        format!("Line {first}")
    } else {
        format!("Lines {first}–{last}")
    };
    if let Some(total) = total {
        location.push_str(&format!(" of {total}"));
    }
    snippet.partial |= selection.is_some_and(|s| s.last > last);
    snippet.location = location;
    snippet
}

// Discord uses the fence language for native highlighting. Blood is close
// enough to Rust to share its grammar while keeping its own display name.
pub(super) fn syntax(name: &str) -> (&'static str, &'static str) {
    let file = name.rsplit('/').next().unwrap_or(name);
    match file
        .rsplit('.')
        .next()
        .unwrap_or(file)
        .to_ascii_lowercase()
        .as_str()
    {
        "blood" => ("rust", "Blood"),
        "rs" => ("rust", "Rust"),
        "tsx" | "ts" | "mts" | "cts" => ("ts", "TypeScript"),
        "js" | "jsx" | "mjs" | "cjs" => ("js", "JavaScript"),
        "py" | "pyi" => ("py", "Python"),
        "go" => ("go", "Go"),
        "java" => ("java", "Java"),
        "cs" => ("cs", "C#"),
        "c" | "h" => ("c", "C"),
        "cc" | "cpp" | "hpp" | "cxx" => ("cpp", "C++"),
        "rb" => ("ruby", "Ruby"),
        "ex" | "exs" => ("elixir", "Elixir"),
        "php" => ("php", "PHP"),
        "swift" => ("swift", "Swift"),
        "kt" | "kts" => ("kotlin", "Kotlin"),
        "lua" => ("lua", "Lua"),
        "zig" => ("zig", "Zig"),
        "sh" | "bash" | "zsh" => ("bash", "Shell"),
        "json" | "jsonc" => ("json", "JSON"),
        "toml" => ("toml", "TOML"),
        "yml" | "yaml" => ("yaml", "YAML"),
        "sql" => ("sql", "SQL"),
        "html" | "htm" => ("html", "HTML"),
        "css" => ("css", "CSS"),
        "md" | "mdx" | "markdown" => ("md", "Markdown"),
        "xml" | "svg" => ("xml", "XML"),
        "diff" | "patch" => ("diff", "Diff"),
        "vue" => ("html", "Vue"),
        "svelte" => ("html", "Svelte"),
        "scala" => ("scala", "Scala"),
        "dart" => ("dart", "Dart"),
        "fs" | "fsx" => ("fsharp", "F#"),
        "hs" => ("haskell", "Haskell"),
        "nix" => ("nix", "Nix"),
        "r" => ("r", "R"),
        "pl" | "pm" => ("perl", "Perl"),
        "ps1" | "psm1" => ("powershell", "PowerShell"),
        "coffee" => ("coffeescript", "CoffeeScript"),
        "cmake" => ("cmake", "CMake"),
        "graphql" | "gql" => ("graphql", "GraphQL"),
        "jl" => ("julia", "Julia"),
        "scss" => ("scss", "SCSS"),
        "ml" | "mli" => ("ocaml", "OCaml"),
        "astro" => ("html", "Astro"),
        "clj" | "cljs" => ("clojure", "Clojure"),
        "gd" => ("", "GDScript"),
        "dockerfile" => ("dockerfile", "Dockerfile"),
        _ => ("", ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copyright_header_can_still_be_selected() {
        let text =
            "/* Copyright 2018 Example\n * SPDX-License-Identifier: MIT\n */\n\nfn main() {}";
        assert_eq!(source(text, Some(5), None, 1500).text, "fn main() {}");
        assert_eq!(
            source(text, Some(5), Lines::parse("L1"), 1500).text,
            "/* Copyright 2018 Example"
        );
    }

    #[test]
    fn selected_code_keeps_its_whitespace_and_actual_range() {
        let code = "\tfirst\r\n    second\n\nlast\n";
        let part = source(code, Some(4), Lines::parse("L2-L4"), 1500);
        assert_eq!(part.text, "    second\n\nlast");
        assert_eq!(part.nearby(code, 1).next(), Some((1, "\tfirst")));
        let last = source(code, Some(4), Lines::parse("L4"), 1500);
        assert_eq!(
            last.nearby(code, 2).collect::<Vec<_>>(),
            [(2, "    second"), (3, ""), (4, "last")]
        );
        assert_eq!(part.location, "Lines 2–4 of 4");
        assert!(!part.partial);
        let part = source(&"ab\n".repeat(80), Some(80), Lines::parse("L14-L70"), 1500);
        assert_eq!(part.text.lines().count(), 18);
        assert_eq!(part.location, "Lines 14–31 of 80");
        assert!(part.partial);
        assert_eq!(source("", Some(0), None, 1500).location, "Empty file");
    }

    #[test]
    fn a_minified_or_unavailable_line_never_substitutes_another_line() {
        let text = format!("first\n{}\nlast", "🪸<".repeat(10000));
        let part = source(&text, None, Lines::parse("L2"), 1500);
        assert!(part.text.starts_with("🪸<") && encoded_len(&part.text) <= 1500);
        assert!(part.partial);
        let part = source(&text, None, Lines::parse("L4294967295"), 1500);
        assert!(part.text.is_empty() && part.location.contains("4294967295"));
    }
}
