//! Highlight a bounded excerpt without shipping language grammars or executing code.
use super::canvas::{BLUE, CYAN, GOLD, GREEN, GREY, Ink, LIGHT, PINK, PURPLE, WHITE};

pub fn line(mut s: &str, syntax: &str) -> Vec<(char, Ink)> {
    if matches!(syntax, "md" | "xml" | "html" | "") {
        let color = if s.trim_start().starts_with('#') {
            BLUE
        } else {
            LIGHT
        };
        return s
            .replace('\t', "    ")
            .chars()
            .map(|c| (c, color))
            .collect();
    }
    let mut cells = Vec::with_capacity(s.len());
    let hash = matches!(
        syntax,
        "py" | "ruby" | "bash" | "yaml" | "toml" | "elixir" | "php" | "dockerfile"
    );
    let dash = matches!(syntax, "sql" | "lua");
    while !s.is_empty() {
        let c = s.as_bytes()[0];
        let (len, ink) = if (c == b'#' && hash)
            || (dash && s.starts_with("--"))
            || (!hash && s.starts_with("//"))
            || s.starts_with("<!--")
        {
            (s.len(), GREY)
        } else if s.starts_with("/*") {
            (s.find("*/").map_or(s.len(), |i| i + 2), GREY)
        } else if matches!(c, b'"' | 39 | 96) {
            let mut escaped = false;
            let mut end = s.len();
            for (i, &b) in s.as_bytes().iter().enumerate().skip(1) {
                if !escaped && b == c {
                    end = i + 1;
                    break;
                }
                escaped = !escaped && b == b'\\';
            }
            (end, GREEN)
        } else if c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$') {
            let len = s
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
                .count();
            let word = &s[..len];
            let ink = match word {
                "fn" | "priv" | "pub" | "mod" | "needs" | "namespace" | "use" | "impl"
                | "trait" | "where" | "as" | "if" | "then" | "else" | "while" | "for" | "of"
                | "in" | "is" | "try" | "throw" | "throws" | "catch" | "finally" | "return"
                | "yield" | "await" | "async" | "import" | "from" | "package" | "let" | "mut"
                | "const" | "static" | "var" | "def" | "func" | "function" | "class"
                | "interface" | "type" | "struct" | "enum" | "export" | "default" | "match"
                | "case" | "switch" | "break" | "continue" | "new" | "public" | "private"
                | "protected" | "end" | "do" | "and" | "or" | "not" => PINK,
                "str" | "string" | "char" | "bool" | "boolean" | "int" | "float" | "number"
                | "void" | "u8" | "u16" | "u32" | "u64" | "usize" | "i8" | "i16" | "i32"
                | "i64" | "isize" | "f32" | "f64" | "self" | "this" => CYAN,
                "true" | "false" | "nil" | "null" | "undefined" | "True" | "False" | "None" => GOLD,
                _ if c.is_ascii_digit() => GOLD,
                _ if s[len..].starts_with(['(', '!']) => PURPLE,
                _ if c.is_ascii_uppercase() => CYAN,
                _ => WHITE,
            };
            (len, ink)
        } else {
            let ink = if b"=<>+-*/&|%?!".contains(&c) {
                BLUE
            } else {
                LIGHT
            };
            (s.chars().next().unwrap().len_utf8(), ink)
        };
        for ch in s[..len].chars() {
            if ch == '\t' {
                cells.resize(cells.len() + 4 - cells.len() % 4, (' ', ink));
            } else {
                cells.push((ch, ink));
            }
        }
        s = &s[len..];
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blood_tokens_preserve_the_code_and_do_not_treat_strings_as_comments() {
        let sample =
            "priv fn color(s: str) needs { Console } { env(\"https://example.org\") } // note";
        let cells = line(sample, "rust");
        assert_eq!(cells.iter().map(|&(c, _)| c).collect::<String>(), sample);
        for (text, expected) in [
            ("priv", PINK),
            ("color", PURPLE),
            ("needs", PINK),
            ("Console", CYAN),
            ("https://", GREEN),
            ("// note", GREY),
        ] {
            let at = sample.find(text).unwrap();
            assert!(
                cells[at..at + text.len()]
                    .iter()
                    .all(|&(_, ink)| ink == expected)
            );
        }
    }
    #[test]
    fn tabs_and_unicode_are_preserved_across_tokens() {
        for language in ["rust", "py", "ts", "md", "diff", ""] {
            let cells = line("\tlet имя = 'café';", language);
            assert_eq!(
                cells.iter().map(|&(c, _)| c).collect::<String>(),
                "    let имя = 'café';"
            );
        }
    }
}
