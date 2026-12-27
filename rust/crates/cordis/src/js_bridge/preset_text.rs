//! The text of a preset as `agentPresets.readDocument` gives it: rc.4 writes the
//! entry list with the `yaml` package, single quotes first and no line limit.
//! Plugins copy, compare and search that text.
use dsh_prelude::serde_json::{Value, to_string};

use super::yaml_dialect::is_js_expr;

/// Write an entry list as rc.4's `stringifyEntryYaml(value, { lineWidth: -1 })`.
pub fn stringify_preset_yaml(entries: &Value) -> String {
    let mut out = String::new();
    write(entries, "", &mut out);
    out.push('\n');
    out
}

/// Write `value`, whose first line stands after what was written and whose
/// further lines start with `indent`.
fn write(value: &Value, indent: &str, out: &mut String) {
    if let Some(source) = is_js_expr(value) {
        out.push_str("!!js ");
        out.push_str(&text(source, indent, false, false));
        return;
    }
    let inner = format!("{indent}  ");
    match value {
        Value::String(value) => out.push_str(&text(value, indent, false, true)),
        Value::Number(number) => out.push_str(&number_text(number)),
        Value::Array(items) if !items.is_empty() => {
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                    out.push_str(indent);
                }
                out.push_str("- ");
                write(item, &inner, out);
            }
        }
        Value::Object(fields) if !fields.is_empty() => {
            for (index, (key, value)) in fields.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                    out.push_str(indent);
                }
                out.push_str(&text(key, &inner, true, true));
                out.push(':');
                let block = is_js_expr(value).is_none()
                    && match value {
                        Value::Array(items) => !items.is_empty(),
                        Value::Object(fields) => !fields.is_empty(),
                        _ => false,
                    };
                if block {
                    out.push('\n');
                    out.push_str(&inner);
                } else {
                    out.push(' ');
                }
                write(value, &inner, out);
            }
        }
        other => out.push_str(&other.to_string()),
    }
}

/// As JavaScript prints a number.
fn number_text(number: &dsh_prelude::serde_json::Number) -> String {
    match number.as_f64() {
        Some(float) if number.is_f64() && float.fract() == 0.0 && float.abs() < 1e21 => format!("{float:.0}"),
        _ => number.to_string(),
    }
}

/// One string or expression source. `typed` is a string, which must not read
/// back as another type; a `key` stays on its line.
fn text(value: &str, indent: &str, key: bool, typed: bool) -> String {
    let control = |c: char| matches!(c, '\0'..='\x08' | '\x0b'..='\x1f' | '\x7f'..='\u{9f}');
    if value.contains(control) {
        return double_quoted(value, indent, key);
    }
    if value.contains('\n') {
        return if key { quoted(value, indent, key) } else { block(value, indent) };
    }
    if reads_as_syntax(value) || typed && reads_as_other_type(value) {
        return quoted(value, indent, key);
    }
    value.to_owned()
}

fn reads_as_syntax(value: &str) -> bool {
    let chars: Vec<char> = value.chars().collect();
    let blank = |c: char| c == ' ' || c == '\t';
    let Some((&first, rest)) = chars.split_first() else {
        return false;
    };
    "\t ,[]{}#&*!|>'\"%@`".contains(first)
        || matches!(first, '?' | '-') && rest.first().is_none_or(|&next| blank(next))
        || chars.windows(2).any(|pair| pair[0] == ':' && blank(pair[1]) || blank(pair[0]) && pair[1] == '#')
        || chars.last().is_some_and(|&last| blank(last) || last == ':')
}

/// YAML 1.2's core types: null, booleans, integers and floats.
fn reads_as_other_type(value: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    if matches!(
        value,
        "" | "~" | "null" | "Null" | "NULL" | "true" | "True" | "TRUE" | "false" | "False" | "FALSE" | ".nan" | ".NaN" | ".NAN"
    ) {
        return true;
    }
    if let Some(octal) = value.strip_prefix("0o") {
        return !octal.is_empty() && octal.bytes().all(|byte| matches!(byte, b'0'..=b'7'));
    }
    if let Some(hex) = value.strip_prefix("0x") {
        return !hex.is_empty() && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    let unsigned = |part: &str| part.strip_prefix(['-', '+']).unwrap_or(part).to_owned();
    let number = unsigned(value);
    if matches!(number.as_str(), ".inf" | ".Inf" | ".INF") {
        return true;
    }
    let (mantissa, exponent) = match number.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(unsigned(exponent))),
        None => (number.as_str(), None),
    };
    let fraction = match mantissa.split_once('.') {
        Some(("", fraction)) => digits(fraction),
        Some((whole, fraction)) => digits(whole) && (fraction.is_empty() || digits(fraction)),
        None => digits(mantissa),
    };
    fraction && exponent.is_none_or(|exponent| digits(&exponent))
}

fn quoted(value: &str, indent: &str, key: bool) -> String {
    if value.contains('\n') || value.contains('\'') && !value.contains('"') {
        return double_quoted(value, indent, key);
    }
    format!("'{}'", value.replace('\'', "''"))
}

/// A JSON string; a long one that is no key breaks its lines at line feeds.
fn double_quoted(value: &str, indent: &str, key: bool) -> String {
    let json: Vec<char> = to_string(value).unwrap_or_default().chars().collect();
    let broken = !key && json.iter().map(|c| c.len_utf16()).sum::<usize>() >= 40;
    let at = |index: usize| json.get(index).copied().unwrap_or('\0');
    let line_feed = |index: usize| at(index) == '\\' && at(index + 1) == 'n';
    let mut out = String::new();
    let mut i = 0;
    while i < json.len() {
        // A blank before a line feed would fold away.
        if json[i] == ' ' && line_feed(i + 1) {
            out.push_str("\\ ");
            i += 1;
        }
        if json[i] != '\\' {
            out.push(json[i]);
            i += 1;
        } else if at(i + 1) == 'u' {
            let code: String = json[i + 2..i + 6].iter().collect();
            match code.as_str() {
                "0000" => out.push_str("\\0"),
                "0007" => out.push_str("\\a"),
                "000b" => out.push_str("\\v"),
                "001b" => out.push_str("\\e"),
                code => out.push_str(&format!("\\x{}", &code[2..])),
            }
            i += 6;
        } else if line_feed(i) && broken && at(i + 2) != '"' {
            out.push_str("\n\n");
            while line_feed(i + 2) && at(i + 4) != '"' {
                out.push('\n');
                i += 2;
            }
            out.push_str(indent);
            if at(i + 2) == ' ' {
                out.push('\\');
            }
            i += 2;
        } else {
            out.extend([json[i], at(i + 1)]);
            i += 2;
        }
    }
    out
}

/// A `|` block of a string with line feeds.
fn block(value: &str, indent: &str) -> String {
    let blank = |c: char| c == ' ' || c == '\t';
    if value.ends_with(blank) && value.trim_end_matches(blank).ends_with('\n') {
        return quoted(value, indent, false);
    }
    let body = value.trim_end_matches(|c| c == '\n' || blank(c));
    let tail = &value[body.len()..];
    let chomp = match tail.find('\n') {
        None => "-",
        Some(at) if body.is_empty() || at != tail.len() - 1 => "+",
        Some(_) => "",
    };
    let tail = tail.strip_suffix('\n').unwrap_or(tail);
    let lead = body.len() - body.trim_start_matches([' ', '\n']).len();
    let marked = if body[..lead].contains(' ') { "2" } else { "" };
    format!("|{marked}{chomp}\n{indent}{}{}", indented(body, indent), indented(tail, indent))
}

/// `indent` after every run of line feeds that text follows.
fn indented(text: &str, indent: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '\n' && chars.peek().is_some_and(|&next| next != '\n') {
            out.push_str(indent);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::from_str;

    /// Each case is a value and the text rc.4 wrote for it.
    #[test]
    fn a_preset_is_written_as_the_original_writes_it() {
        let cases: Vec<(Value, String)> = from_str(include_str!("preset_text_cases.json")).unwrap();
        assert!(cases.len() > 100);
        for (value, expected) in cases {
            assert_eq!(stringify_preset_yaml(&value), expected, "{value}");
        }
    }
}
