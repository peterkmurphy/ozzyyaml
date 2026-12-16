//! Scalar formatting: plain / single-quoted / double-quoted selection.

use ozzyyaml::Value;

/// Format a float so Core schema re-parses it as a float.
pub(crate) fn format_float(f: f64) -> String {
    if f.is_nan() {
        return ".nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { ".inf" } else { "-.inf" }.into();
    }
    let text = f.to_string();
    // `1` would re-parse as an int; keep it a float.
    if text.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        format!("{text}.0")
    } else {
        text
    }
}

/// Format a string scalar, quoting only when needed.
pub(crate) fn format_string(s: &str) -> String {
    if needs_double_quotes(s) {
        double_quoted(s)
    } else if needs_single_quotes(s) {
        format!("'{}'", s.replace('\'', "''"))
    } else {
        s.to_owned()
    }
}

/// YAML 1.2 §5.1 printable characters — everything else needs double-quoted escapes.
fn is_yaml_non_printable(c: char) -> bool {
    !matches!(
        c as u32,
        0x9 | 0xa | 0xd | 0x20..=0x7e | 0x85 | 0xa0..=0xd7ff | 0xe000..=0xfffd | 0x10000..=0x10ffff
    )
}

fn is_special_char(c: char) -> bool {
    // Controls (incl. `\n`/`\t`) need double-quoted escapes so roundtrip does
    // not fold; YAML non-printables (e.g. U+FFFF) are not always `is_control`.
    c.is_control()
        || is_yaml_non_printable(c)
        || matches!(
            c,
            '\u{85}' | '\u{a0}' | '\u{feff}' | '\u{2028}' | '\u{2029}'
        )
}

fn needs_double_quotes(s: &str) -> bool {
    s.chars().any(is_special_char) || has_document_marker_line(s)
}

/// A line that begins with `---` / `...` cannot appear inside a multiline
/// single-quoted scalar — the scanner treats it as a document marker.
fn has_document_marker_line(s: &str) -> bool {
    s.split('\n')
        .any(|line| line.starts_with("---") || line.starts_with("..."))
}

fn needs_single_quotes(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    if s.starts_with(char::is_whitespace) || s.ends_with(char::is_whitespace) {
        return true;
    }
    if let Some(first) = s.chars().next() {
        if "-?:,[]{}#&*!|>'\"%@`".contains(first) {
            return true;
        }
    }
    if s.starts_with("---") || s.starts_with("...") {
        return true;
    }
    if s.contains(": ") || s.contains(" #") || s.ends_with(':') {
        return true;
    }
    if s.contains([',', '[', ']', '{', '}']) {
        return true;
    }
    // Would a plain scalar resolve to something other than this string?
    !matches!(ozzyyaml::from_str(s), Ok(Value::String(ref back)) if back == s)
}

fn escape_char(c: char) -> String {
    match c {
        '"' => "\\\"".into(),
        '\\' => "\\\\".into(),
        '\0' => "\\0".into(),
        '\u{7}' => "\\a".into(),
        '\u{8}' => "\\b".into(),
        '\t' => "\\t".into(),
        '\n' => "\\n".into(),
        '\u{b}' => "\\v".into(),
        '\u{c}' => "\\f".into(),
        '\r' => "\\r".into(),
        '\u{1b}' => "\\e".into(),
        '\u{85}' => "\\N".into(),
        '\u{a0}' => "\\_".into(),
        '\u{2028}' => "\\L".into(),
        '\u{2029}' => "\\P".into(),
        c if is_special_char(c) => {
            let n = c as u32;
            if n <= 0xff {
                format!("\\x{n:02x}")
            } else if n <= 0xffff {
                format!("\\u{n:04x}")
            } else {
                format!("\\U{n:08x}")
            }
        }
        c => c.to_string(),
    }
}

/// PyYAML's "break here" predicate for a character inside a double-quoted scalar.
fn pyyaml_break_char(c: char) -> bool {
    matches!(
        c,
        '"' | '\\' | '\u{85}' | '\u{2028}' | '\u{2029}' | '\u{feff}'
    ) || !(('\u{20}'..='\u{7e}').contains(&c)
        || ('\u{a0}'..='\u{d7ff}').contains(&c)
        || ('\u{e000}'..='\u{fffd}').contains(&c))
}

/// Double-quoted form using the same escape set the parser accepts (§7.3.2).
pub(crate) fn double_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        out.push_str(&escape_char(c));
    }
    out.push('"');
    out
}

/// PyYAML `Emitter.write_double_quoted` with `best_width` line wrapping.
///
/// `column` is the column where the opening `"` sits; `indent` is the indent
/// level (spaces = `2 * indent`) used for continuation lines.
pub(crate) fn double_quoted_canonical(
    s: &str,
    mut column: usize,
    indent: usize,
    best_width: usize,
) -> String {
    // PyYAML continues wrapped double-quoted scalars at `indent + best_indent`
    // (best_indent defaults to 2), even when the node itself sits at indent 0.
    let indent_spaces = "  ".repeat(indent + 1);
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    column += 1;

    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut start = 0usize;
    let mut end = 0usize;
    while end <= len {
        let ch = chars.get(end).copied();
        if ch.is_none() || ch.is_some_and(pyyaml_break_char) {
            if start < end {
                let data: String = chars[start..end].iter().collect();
                column += end - start;
                out.push_str(&data);
                start = end;
            }
            if let Some(c) = ch {
                let data = escape_char(c);
                column += data.chars().count();
                out.push_str(&data);
                start = end + 1;
            }
        }
        // PyYAML: `0 < end < len(text)-1`
        if end > 0
            && len > 0
            && end < len - 1
            && (ch == Some(' ') || start >= end)
            && column + end.saturating_sub(start) > best_width
        {
            if start < end {
                let data: String = chars[start..end].iter().collect();
                out.push_str(&data);
                start = end;
            }
            out.push('\\');
            out.push('\n');
            out.push_str(&indent_spaces);
            column = indent_spaces.len();
            if start < len && chars[start] == ' ' {
                out.push('\\');
                column += 1;
            }
        }
        end += 1;
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_named_escape_for_backspace() {
        assert_eq!(double_quoted("\u{8}"), "\"\\b\"");
    }

    #[test]
    fn emits_hex_for_other_controls() {
        assert_eq!(double_quoted("\u{1}"), "\"\\x01\"");
    }

    #[test]
    fn noncharacter_ffff_uses_double_quotes() {
        // U+FFFF is YAML-non-printable (§5.1) but not Rust `char::is_control`.
        assert!(needs_double_quotes("\u{ffff}"));
        assert_eq!(format_string("\u{ffff}"), "\"\\uffff\"");
        let yaml = format_string("x\u{ffff}y");
        let value = ozzyyaml::from_str(&format!("{yaml}\n")).expect("reparse");
        assert_eq!(value, Value::String("x\u{ffff}y".into()));
    }

    #[test]
    fn embedded_document_marker_line_uses_double_quotes() {
        let s = "1\n\n- b\n--- b";
        assert!(needs_double_quotes(s));
        let yaml = format!("{}\n", format_string(s));
        let value = ozzyyaml::from_str(&yaml).expect("reparse");
        assert_eq!(value, Value::String(s.into()));
    }

    #[test]
    fn canonical_double_quoted_wraps_like_pyyaml() {
        let s = "Sammy Sosa completed another fine season with great stats.\n\n  63 Home Runs\n  0.288 Batting Average\n\nWhat a year!\n";
        let out = double_quoted_canonical(s, 6, 0, 80);
        assert!(
            out.contains("\\\n  \\  0.288"),
            "expected PyYAML-style wrap + indent, got {out:?}"
        );
    }
}
