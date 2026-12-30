//! The fonts an Office document asks for, and what replaces those that are not
//! installed.

use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::PathBuf;

use quick_xml::Reader;
use quick_xml::events::Event;

const MAX_ENTRIES: usize = 20_000;
const MAX_UNCOMPRESSED_BYTES: u64 = 512 << 20;

/// Families that can stand in for each other, best first.
const FALLBACKS: &[&[&str]] = &[
    &["Calibri", "Carlito"],
    &["Calibri Light", "Carlito", "Calibri"],
    &["Cambria", "Caladea"],
    &[
        "宋体",
        "SimSun",
        "NSimSun",
        "Songti SC",
        "STSong",
        "Noto Serif CJK SC",
        "Noto Serif SC",
        "Source Han Serif SC",
    ],
    &[
        "黑体",
        "SimHei",
        "Heiti SC",
        "STHeiti",
        "Noto Sans CJK SC",
        "Noto Sans SC",
        "Source Han Sans SC",
    ],
    &[
        "微软雅黑",
        "Microsoft YaHei",
        "Microsoft YaHei UI",
        "PingFang SC",
        "Noto Sans CJK SC",
        "Noto Sans SC",
    ],
    &["楷体", "KaiTi", "Kaiti SC", "STKaiti", "LXGW WenKai"],
    &[
        "仿宋",
        "FangSong",
        "STFangsong",
        "Songti SC",
        "Noto Serif CJK SC",
    ],
    &[
        "sans-serif",
        "Arial",
        "Liberation Sans",
        "Helvetica",
        "DejaVu Sans",
        "Calibri",
        "Calibri Light",
        "Carlito",
        "Microsoft YaHei",
        "Microsoft YaHei UI",
        "微软雅黑",
        "PingFang SC",
        "Noto Sans CJK SC",
        "Noto Sans SC",
        "Source Han Sans SC",
        "SimHei",
        "黑体",
        "Heiti SC",
        "STHeiti",
    ],
    &[
        "serif",
        "Times New Roman",
        "Liberation Serif",
        "Times",
        "DejaVu Serif",
        "Cambria",
        "Caladea",
        "SimSun",
        "NSimSun",
        "宋体",
        "Songti SC",
        "STSong",
        "Noto Serif CJK SC",
        "Noto Serif SC",
        "Source Han Serif SC",
    ],
    &[
        "monospace",
        "Courier New",
        "Liberation Mono",
        "DejaVu Sans Mono",
        "Menlo",
        "Monaco",
        "Courier",
        "NSimSun",
        "Noto Sans Mono CJK SC",
        "Microsoft YaHei",
        "Microsoft YaHei UI",
        "微软雅黑",
        "PingFang SC",
        "Noto Sans CJK SC",
        "Noto Sans SC",
        "Source Han Sans SC",
        "SimHei",
        "黑体",
        "Heiti SC",
        "STHeiti",
    ],
    &[
        "Symbol",
        "Standard Symbols PS",
        "Symbola",
        "Segoe UI Symbol",
        "Apple Symbols",
        "FreeSerif",
        "DejaVu Sans",
    ],
];

/// A family no installed font has, and the installed one used instead.
#[derive(Debug, PartialEq)]
pub struct Missing {
    pub family: String,
    pub substitute: Option<String>,
}

fn normalize(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '_'))
        .collect()
}

/// Families by normalized name, each once, in the document's order.
pub type Families = Vec<(String, String)>;

/// The families a DOCX or PPTX names in its text. `None` when the archive is not such a document.
pub fn families(bytes: &[u8], format: &str) -> Option<Families> {
    let main = match format {
        "docx" => "word/document.xml",
        "pptx" => "ppt/presentation.xml",
        _ => return None,
    };
    let entries = entries(bytes)?;
    let names: BTreeSet<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    if !names.contains("[Content_Types].xml") || !names.contains(main) {
        return None;
    }
    let mut found = Families::new();
    for entry in &entries {
        let part = (entry.name.starts_with("word/") || entry.name.starts_with("ppt/"))
            && entry.name.ends_with(".xml")
            && !entry.name.ends_with("/fontTable.xml")
            && !entry.name.contains("/theme/");
        if part && let Some(xml) = entry.contents(bytes) {
            declared(&xml, &mut found);
        }
    }
    Some(found)
}

fn declared(xml: &[u8], found: &mut Families) {
    let mut reader = Reader::from_reader(xml);
    let mut families = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => {
                let word = tag.local_name().as_ref() == b"rFonts";
                for attribute in tag.attributes().flatten() {
                    let names_font = match attribute.key.local_name().as_ref() {
                        b"ascii" | b"hAnsi" | b"eastAsia" | b"cs" => word,
                        b"typeface" => true,
                        _ => false,
                    };
                    if names_font && let Ok(value) = std::str::from_utf8(&attribute.value) {
                        let value = quick_xml::escape::unescape(value)
                            .map_or_else(|_| value.to_owned(), |value| value.into_owned());
                        families.push(value);
                    }
                }
            }
            Ok(Event::Eof) => break,
            // A damaged part names no fonts.
            Err(_) => return,
            Ok(_) => {}
        }
    }
    for family in families.iter().flat_map(|names| names.split(';')) {
        let family = family.trim();
        // `+mn-lt` and its like stand for the theme's fonts.
        if !family.is_empty() && !family.starts_with('+') {
            let key = normalize(family);
            match found.iter_mut().find(|(name, _)| *name == key) {
                Some((_, spelling)) => *spelling = family.to_owned(),
                None => found.push((key, family.to_owned())),
            }
        }
    }
}

struct Entry {
    name: String,
    deflated: bool,
    compressed: usize,
    size: u64,
    /// Where the entry's own header starts.
    header: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?).into())
}

fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// The archive's directory; `None` when it is damaged, repeats a name or is
/// over a limit.
fn entries(bytes: &[u8]) -> Option<Vec<Entry>> {
    const END: &[u8] = b"PK\x05\x06";
    const FILE: &[u8] = b"PK\x01\x02";
    let end = bytes.windows(END.len()).rposition(|window| window == END)?;
    let count = u16_at(bytes, end + 10)?;
    let mut at = u32_at(bytes, end + 16)?;
    if count > MAX_ENTRIES {
        return None;
    }
    let mut entries = Vec::with_capacity(count);
    let mut names = BTreeSet::new();
    let mut total = 0;
    for _ in 0..count {
        if bytes.get(at..at + 4)? != FILE {
            return None;
        }
        let name_length = u16_at(bytes, at + 28)?;
        let name = bytes.get(at + 46..at + 46 + name_length)?;
        let entry = Entry {
            name: String::from_utf8_lossy(name).into_owned(),
            deflated: match u16_at(bytes, at + 10)? {
                0 => false,
                8 => true,
                _ => return None,
            },
            compressed: u32_at(bytes, at + 20)?,
            size: u32_at(bytes, at + 24)? as u64,
            header: u32_at(bytes, at + 42)?,
        };
        total += entry.size;
        if total > MAX_UNCOMPRESSED_BYTES || !names.insert(entry.name.clone()) {
            return None;
        }
        entries.push(entry);
        at += 46 + name_length + u16_at(bytes, at + 30)? + u16_at(bytes, at + 32)?;
    }
    Some(entries)
}

impl Entry {
    fn contents(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let start =
            self.header + 30 + u16_at(bytes, self.header + 26)? + u16_at(bytes, self.header + 28)?;
        let data = bytes.get(start..start.checked_add(self.compressed)?)?;
        if !self.deflated {
            return Some(data.to_vec());
        }
        let mut contents = Vec::new();
        flate2::read::DeflateDecoder::new(data)
            .take(self.size)
            .read_to_end(&mut contents)
            .ok()?;
        Some(contents)
    }
}

/// The families of the font files, by normalized name.
fn installed(files: &[PathBuf]) -> HashMap<String, String> {
    let mut database = fontdb::Database::new();
    for file in files {
        // A file that is not a readable font adds no family.
        let _ = database.load_font_file(file);
    }
    let mut families = HashMap::new();
    for face in database.faces() {
        if let Some((first, _)) = face.families.first() {
            for (name, _) in &face.families {
                families
                    .entry(normalize(name))
                    .or_insert_with(|| first.clone());
            }
        }
    }
    families
}

/// Which of the `wanted` families none of the font files has.
pub fn missing(wanted: &[(String, String)], files: &[PathBuf]) -> Vec<Missing> {
    if wanted.is_empty() {
        return Vec::new();
    }
    choose(wanted, &installed(files))
}

fn choose(wanted: &[(String, String)], installed: &HashMap<String, String>) -> Vec<Missing> {
    const GENERIC: [&str; 7] = [
        "serif",
        "sansserif",
        "monospace",
        "cursive",
        "fantasy",
        "systemui",
        "symbol",
    ];
    wanted
        .iter()
        .filter(|(key, _)| !installed.contains_key(key) && !GENERIC.contains(&key.as_str()))
        .map(|(key, family)| {
            let has =
                |group: &&&[&str], name: &str| group.iter().any(|family| normalize(family) == name);
            let named: Vec<_> = FALLBACKS.iter().filter(|group| has(group, key)).collect();
            let generic = named
                .iter()
                .flat_map(|group| group.iter())
                .map(|family| normalize(family))
                .find(|name| matches!(name.as_str(), "serif" | "sansserif" | "monospace"))
                .unwrap_or_else(|| "sansserif".to_owned());
            let general = FALLBACKS.iter().filter(|group| has(group, &generic));
            let substitute = named
                .iter()
                .copied()
                .chain(general)
                .flat_map(|group| group.iter())
                .find_map(|family| installed.get(&normalize(family)))
                .cloned();
            Missing {
                family: family.clone(),
                substitute,
            }
        })
        .collect()
}

/// Families that every document may draw with: bullets, symbols and the usual
/// stand-ins.
const BASE: [&str; 11] = [
    "Arial",
    "Times New Roman",
    "Helvetica",
    "Times",
    "Courier New",
    "Courier",
    "Menlo",
    "Symbol",
    "Apple Symbols",
    "Wingdings",
    "Zapf Dingbats",
];

/// The XML parts of a document that carry its text and styles.
fn parts(bytes: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let parts = entries(bytes)?
        .into_iter()
        .filter(|entry| {
            ["word/", "ppt/", "xl/"].iter().any(|folder| entry.name.starts_with(folder))
                && entry.name.ends_with(".xml")
        })
        .filter_map(|entry| Some((entry.name.clone(), entry.contents(bytes)?)))
        .collect();
    Some(parts)
}

/// The families a DOCX, PPTX or XLSX names in its text and styles.
pub fn named(bytes: &[u8], format: &str) -> Option<Families> {
    if format != "xlsx" {
        return families(bytes, format);
    }
    let parts = parts(bytes)?;
    parts.iter().find(|(name, _)| name == "xl/workbook.xml")?;
    let mut found = Families::new();
    for (name, xml) in &parts {
        if name == "xl/styles.xml" || name == "xl/sharedStrings.xml" {
            elements(xml, &[b"name", b"rFont"], b"val", &mut found);
        }
    }
    Some(found)
}

/// The values of `attribute` on the elements called one of `tags`.
fn elements(xml: &[u8], tags: &[&[u8]], attribute: &[u8], found: &mut Families) {
    let mut reader = Reader::from_reader(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) if tags.contains(&tag.local_name().as_ref()) => {
                for value in tag
                    .attributes()
                    .flatten()
                    .filter(|a| a.key.local_name().as_ref() == attribute)
                {
                    let family = String::from_utf8_lossy(&value.value).trim().to_owned();
                    let key = normalize(&family);
                    if !family.is_empty() && !found.iter().any(|(known, _)| *known == key) {
                        found.push((key, family));
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

/// Whether the usual Latin, Greek and Cyrillic fonts have every character.
fn plain(xml: &[u8]) -> bool {
    let text = String::from_utf8_lossy(xml);
    // A character written as a number could be any.
    !text.contains("&#")
        && text.chars().all(|c| {
            matches!(c, '\0'..='\u{52f}' | '\u{1e00}'..='\u{2bff}' | '\u{f000}'..='\u{f0ff}' | '\u{feff}')
        })
}

/// The files among `installed` that the document can draw with, so that the
/// engine does not read every font of the computer. All of them when the text
/// may need a font it does not name, as for Chinese or emoji.
pub fn needed(bytes: &[u8], wanted: &Families, installed: Vec<PathBuf>) -> Vec<PathBuf> {
    let Some(parts) = parts(bytes) else {
        return installed;
    };
    let mut names = wanted.clone();
    for (name, xml) in &parts {
        if name.contains("/theme/") {
            elements(xml, &[b"latin", b"ea", b"cs"], b"typeface", &mut names);
        } else if !name.ends_with("/fontTable.xml") {
            if !plain(xml) {
                return installed;
            }
            // Symbols name their font here.
            elements(xml, &[b"sym"], b"font", &mut names);
        }
    }
    for family in BASE {
        names.push((normalize(family), family.to_owned()));
    }
    let substitutes: Vec<String> = missing(&names, &installed)
        .into_iter()
        .filter_map(|font| font.substitute)
        .collect();
    let keys: BTreeSet<String> = names
        .into_iter()
        .map(|(key, _)| key)
        .chain(substitutes.iter().map(|name| normalize(name)))
        .collect();
    let mut database = fontdb::Database::new();
    for file in &installed {
        let _ = database.load_font_file(file);
    }
    let chosen: BTreeSet<&PathBuf> = database
        .faces()
        .filter(|face| face.families.iter().any(|(name, _)| keys.contains(&normalize(name))))
        .filter_map(|face| match &face.source {
            fontdb::Source::File(path) => installed.iter().find(|file| *file == path),
            _ => None,
        })
        .collect();
    if chosen.is_empty() {
        return installed;
    }
    chosen.into_iter().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_parts_name_fonts_and_theme_references_do_not() {
        let mut found = Families::new();
        declared(
            br#"<w:p xmlns:w="x"><w:rFonts w:ascii="Foo Sans" w:hint="Bar"/><a:latin typeface="+mn-lt"/><a:ea typeface="A &amp; B"/></w:p>"#,
            &mut found,
        );
        let names: Vec<_> = found.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(names, ["Foo Sans", "A & B"]);
    }

    #[test]
    fn a_missing_family_takes_the_first_installed_relative() {
        let wanted =
            ["Arial", "Cambria", "Unheard Of"].map(|name| (normalize(name), name.to_owned()));
        let installed: HashMap<_, _> = ["Arial", "Caladea"]
            .map(|name| (normalize(name), name.to_owned()))
            .into();
        let missing = |family: &str, substitute: &str| Missing {
            family: family.to_owned(),
            substitute: Some(substitute.to_owned()),
        };
        assert_eq!(
            choose(&wanted, &installed),
            [
                missing("Cambria", "Caladea"),
                missing("Unheard Of", "Arial")
            ]
        );
    }

    #[test]
    fn other_bytes_are_no_document() {
        assert_eq!(families(b"PK\x03\x04rest", "docx"), None);
    }

    #[test]
    fn text_beyond_the_usual_scripts_keeps_every_font() {
        assert!(plain("Grüße — Привет • 5 €".as_bytes()));
        for other in ["中文", "😀", "&#x4E2D;"] {
            assert!(!plain(other.as_bytes()), "{other}");
        }
    }
}
