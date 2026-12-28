//! Canonical plugin references. Draft and transcript ranges are UTF-8 bytes.
use std::ops::Range;

pub fn is_plugin_package_name(name: &str) -> bool {
    fn part(s: &str) -> bool {
        let alnum = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
        s.bytes().next().is_some_and(alnum) && s.bytes().all(|c| alnum(c) || b"._~-".contains(&c))
    }
    match name.strip_prefix('@') {
        Some(rest) => rest
            .split_once('/')
            .is_some_and(|(scope, pkg)| part(scope) && part(pkg)),
        None => part(name),
    }
}

pub fn format_plugin_mention(package: &str, label: Option<&str>) -> Option<String> {
    if !is_plugin_package_name(package) {
        return None;
    }
    let label = label
        .unwrap_or(package)
        .replace('\\', "\\\\")
        .replace(']', "\\]");
    Some(format!("@[{label}](dsh-plugin:{package})"))
}

pub(super) fn next_raw_mention(text: &str, from: usize) -> Option<(Range<usize>, &str, String)> {
    'scan: for (offset, _) in text.get(from..)?.match_indices("@[") {
        let start = from + offset;
        let mut chars = text[start + 2..].char_indices();
        let mut label = String::new();
        while let Some((i, ch)) = chars.next() {
            match ch {
                '\\' => match chars.next()?.1 {
                    '\n' | '\r' | '\u{2028}' | '\u{2029}' => continue 'scan,
                    escaped => label.push(escaped),
                },
                ']' => {
                    let uri_start = start + 2 + i + 2;
                    let Some(rest) = text[start + 2 + i..].strip_prefix("](") else {
                        continue 'scan;
                    };
                    let stop =
                        rest.find(|c: char| c == ')' || c.is_whitespace() || c == '\u{feff}')?;
                    if stop == 0 || !rest[stop..].starts_with(')') {
                        continue 'scan;
                    }
                    return Some((start..uri_start + stop + 1, &rest[..stop], label));
                }
                _ => label.push(ch),
            }
        }
        return None;
    }
    None
}

pub fn next_mention(text: &str, mut from: usize) -> Option<(Range<usize>, String, String)> {
    while let Some((range, uri, label)) = next_raw_mention(text, from) {
        if let Some(package) = uri
            .strip_prefix("dsh-plugin:")
            .filter(|p| is_plugin_package_name(p))
        {
            return Some((range, package.to_owned(), label));
        }
        from = range.end;
    }
    None
}

/// Navigation accepts only the complete spelling of a single folded reference.
pub fn package_of_mention(text: &str) -> Option<String> {
    let (range, name, _) = next_mention(text, 0)?;
    (range == (0..text.len())).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escaped_unicode_labels_round_trip_and_ranges_are_bytes() {
        let label = r"插件 ] \ 🐈";
        let raw = format_plugin_mention("@org/a.b_~-2", Some(label)).unwrap();
        assert_eq!(raw, r"@[插件 \] \\ 🐈](dsh-plugin:@org/a.b_~-2)");
        let text = format!("🦀 @[skip](dsh-plugin:bad/sub) {raw}@[](dsh-plugin:p)");
        let (range, package, decoded) = next_mention(&text, 0).unwrap();
        assert_eq!(&text[range.clone()], raw);
        assert_eq!(package, "@org/a.b_~-2");
        assert_eq!(decoded, label);
        assert_eq!(package_of_mention(&raw).as_deref(), Some("@org/a.b_~-2"));
        assert_eq!(package_of_mention(&text), None);
        assert_eq!(package_of_mention(&format!("{raw} ")), None);
        assert_eq!(next_mention(&text, range.end).unwrap().2, "");
        assert_eq!(
            format_plugin_mention("x", None).unwrap(),
            "@[x](dsh-plugin:x)"
        );
    }
    #[test]
    fn invalid_packages_are_text() {
        for name in [
            "", "@scope", "@a/", "-x", "@a/b/c", "foo@1", "a b", "X", "../x", "@x/.x", "包",
        ] {
            assert!(format_plugin_mention(name, None).is_none());
            assert!(next_mention(&format!("@[label](dsh-plugin:{name})"), 0).is_none());
        }
    }
}
