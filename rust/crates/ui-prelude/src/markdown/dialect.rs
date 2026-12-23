//! Where the product's Markdown differs from CommonMark and GFM: bold beside
//! Chinese, Japanese and Korean text, and local image paths with spaces.

use std::borrow::Cow;

use pulldown_cmark::{CowStr, LinkType, Tag};

use super::{MarkdownKind, MarkdownNode};

/// Punctuation to the parser that no text is written with.
const JOINT: char = '\u{1BC9F}';

const IMAGES: [&str; 13] = [
    "png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "bmp", "ico", "tif", "tiff", "heic", "heif",
];

fn punctuation(ch: char) -> bool {
    let joins = matches!(ch, '\u{300}'..='\u{36F}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{20D0}'..='\u{20FF}' | '\u{E000}'..='\u{F8FF}'
        | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}');
    !ch.is_alphanumeric() && !ch.is_whitespace() && !ch.is_control() && !joins
}

/// Whether `ch` belongs to a script written without spaces around bold text.
pub(super) fn cjk(ch: char) -> bool {
    matches!(ch, '\u{1100}'..='\u{11FF}' | '\u{2E80}'..='\u{2FDF}' | '\u{3001}'..='\u{A4CF}'
        | '\u{A960}'..='\u{A97F}' | '\u{AC00}'..='\u{D7FF}' | '\u{F900}'..='\u{FAFF}'
        | '\u{FF66}'..='\u{FFDC}' | '\u{20000}'..='\u{323AF}')
}

/// Whether one `*` between `before` and `next` cannot open emphasis.
pub(super) fn literal_star(before: Option<char>, next: char) -> bool {
    before.is_some_and(|before| !punctuation(before) && !before.is_whitespace()) && punctuation(next)
}

/// A document in which `**` between a CJK character and punctuation has
/// punctuation on both of its sides, which lets it open and close bold there.
pub(super) struct Joined<'a> {
    pub(super) text: Cow<'a, str>,
    /// Bytes of `text` at which a joint starts, ascending.
    joints: Vec<usize>,
}

impl<'a> Joined<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        let mut out = Self { text: Cow::Borrowed(source), joints: Vec::new() };
        if source.contains(JOINT) {
            return out;
        }
        let (mut text, mut copied, mut at) = (String::new(), 0, 0);
        while let Some(found) = source[at..].find("**") {
            let mut start = at + found;
            let end = source.len() - source[start..].trim_start_matches('*').len();
            at = end;
            let slashes = source[..start].len() - source[..start].trim_end_matches('\\').len();
            start += slashes % 2;
            if end - start < 2 {
                continue;
            }
            let (Some(before), Some(after)) =
                (source[..start].chars().next_back(), source[end..].chars().next())
            else {
                continue;
            };
            let joint = if punctuation(before) && cjk(after) {
                end
            } else if cjk(before) && punctuation(after) {
                start
            } else {
                continue;
            };
            text.push_str(&source[copied..joint]);
            out.joints.push(text.len());
            text.push(JOINT);
            copied = joint;
        }
        if !out.joints.is_empty() {
            text.push_str(&source[copied..]);
            out.text = Cow::Owned(text);
        }
        out
    }

    /// The source offset of an offset in the text.
    pub(super) fn offset(&self, at: usize) -> usize {
        at - self.joints.partition_point(|joint| *joint < at) * JOINT.len_utf8()
    }

    /// `text`, taken from the parsed document, as the source has it.
    pub(super) fn written(&self, text: CowStr<'_>) -> String {
        if self.joints.is_empty() { text.into_string() } else { text.replace(JOINT, "") }
    }

    pub(super) fn tag(&self, tag: Tag<'_>) -> Tag<'static> {
        let mut tag = tag.into_static();
        if self.joints.is_empty() {
            return tag;
        }
        let written = |text: &mut CowStr<'static>| {
            if text.contains(JOINT) {
                *text = text.replace(JOINT, "").into();
            }
        };
        match &mut tag {
            Tag::Link { dest_url, title, id, .. } | Tag::Image { dest_url, title, id, .. } => {
                [dest_url, title, id].into_iter().for_each(written);
            }
            Tag::FootnoteDefinition(name) => written(name),
            _ => {}
        }
        tag
    }
}

/// The label and path of an image that is all of `text`, where the path is a
/// local one with spaces, which CommonMark reads as plain text.
fn spaced_image(text: &str) -> Option<(&str, &str)> {
    let (label, path) = text.strip_prefix("![")?.strip_suffix(')')?.split_once("](")?;
    let drive = path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && (path[1..].starts_with(":/") || path[1..].starts_with(":\\"));
    let rooted = path.starts_with('/') && !path.starts_with("//");
    let local = rooted || drive || path.starts_with("./") || path.starts_with("../");
    let (_, extension) = path.rsplit_once('.')?;
    let image = IMAGES.iter().any(|known| extension.eq_ignore_ascii_case(known));
    let plain = !label.contains([']', '\n']) && !path.contains(['\n', '<', '>', '(', ')', '[', ']', '"', '\'']);
    (local && image && plain && path.contains(' ')).then_some((label, path))
}

/// Make the image of a paragraph or list item that is only a local image with
/// spaces in its path. `source` is the document the node's offsets are in.
pub(super) fn recover_image(paragraph: &mut MarkdownNode, source: &str, base: usize) {
    let (Some(first), Some(last)) = (paragraph.children.first(), paragraph.children.last()) else {
        return;
    };
    let start = first.source.start;
    let Some(text) = source.get(start - base..last.source.end - base) else {
        return;
    };
    let Some((label, path)) = spaced_image(text) else {
        return;
    };
    let mut rest = text;
    let verbatim = paragraph.children.iter().all(|child| match &child.kind {
        MarkdownKind::Text(part) => rest.strip_prefix(part.as_str()).map(|left| rest = left).is_some(),
        _ => false,
    });
    if !verbatim || !rest.is_empty() {
        return;
    }
    let alt = MarkdownNode {
        source: start + 2..start + 2 + label.len(),
        kind: MarkdownKind::Text(label.to_owned()),
        children: Vec::new(),
    };
    paragraph.children = vec![MarkdownNode {
        source: start..start + text.len(),
        kind: MarkdownKind::Container(Tag::Image {
            link_type: LinkType::Inline,
            dest_url: path.to_owned().into(),
            title: "".into(),
            id: "".into(),
        }),
        children: if label.is_empty() { Vec::new() } else { vec![alt] },
    }];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::{parse, parse_with_math};

    /// The text of `source`, with `[b:…]`, `[i:…]` and `[s:…]` around its marks.
    fn shown(source: &str) -> String {
        fn write(nodes: &[MarkdownNode], source: &str, out: &mut String) {
            for node in nodes {
                match &node.kind {
                    MarkdownKind::Text(text) => {
                        assert!(!text.is_empty());
                        assert_eq!(&source[node.source.clone()], text);
                        out.push_str(text);
                    }
                    MarkdownKind::InlineCode(text) => *out += &format!("<{text}>"),
                    MarkdownKind::CodeBlock { text, .. } => *out += &format!("<{text}>"),
                    MarkdownKind::Math { tex, .. } => *out += &format!("<{tex}>"),
                    MarkdownKind::Container(tag) => {
                        let mark = match tag {
                            Tag::Strong => "[b:",
                            Tag::Emphasis => "[i:",
                            Tag::Strikethrough => "[s:",
                            Tag::Image { dest_url, .. } => {
                                *out += &format!("[image {dest_url}:");
                                ""
                            }
                            _ => {
                                write(&node.children, source, out);
                                continue;
                            }
                        };
                        out.push_str(mark);
                        write(&node.children, source, out);
                        out.push(']');
                    }
                    _ => out.push(' '),
                }
            }
        }
        let mut out = String::new();
        write(&parse_with_math(source), source, &mut out);
        out
    }

    #[test]
    fn bold_stands_beside_text_without_spaces() {
        for (source, expected) in [
            ("**注意：**内容", "[b:注意：]内容"),
            ("**Notice:**内容", "[b:Notice:]内容"),
            ("**事件中间件（waterfall）**实现", "[b:事件中间件（waterfall）]实现"),
            ("**事件中间件(waterfall)**实现", "[b:事件中间件(waterfall)]实现"),
            ("**句号。**后续，**Warning!**继续", "[b:句号。]后续，[b:Warning!]继续"),
            ("针对**“重连速度”**，继续", "针对[b:“重连速度”]，继续"),
            ("一条**“N 小、D 大”**的路", "一条[b:“N 小、D 大”]的路"),
            ("采用**（实验性）**方案", "采用[b:（实验性）]方案"),
            ("判定**「现代」**，根因是**走错了一代**，不是", "判定[b:「现代」]，根因是[b:走错了一代]，不是"),
            ("执行**`bluetoothd`**进程", "执行[b:<bluetoothd>]进程"),
            ("**普通**内容 *普通*内容", "[b:普通]内容 [i:普通]内容"),
        ] {
            assert_eq!(shown(source), expected);
        }
    }

    #[test]
    fn other_marks_keep_their_rules() {
        for (source, expected) in [
            ("\\**注意：**内容", "**注意：**内容"),
            ("`**注意：**内容`", "<**注意：**内容>"),
            ("```md\n**注意：**内容\n```", "<**注意：**内容\n>"),
            ("**Notice:**text", "**Notice:**text"),
            ("*提醒！*继续", "*提醒！*继续"),
            ("$**注意：**内容$", "<**注意：**内容>"),
            ("word**“引号”**word", "word**“引号”**word"),
            ("词*“引号”*继续", "词*“引号”*继续"),
            ("约 10~20 分钟，或 30~40 分钟，~~删除~~", "约 10~20 分钟，或 30~40 分钟，[s:删除]"),
            ("about ~30 **lines**~ more", "about ~30 [b:lines]~ more"),
        ] {
            assert_eq!(shown(source), expected);
        }
    }

    #[test]
    fn links_and_code_keep_what_is_written() {
        let nodes = parse("[链接](https://a.b/：**字 \"题：**字\")\n\n```x：**字\na\n```");
        let MarkdownKind::Container(Tag::Link { dest_url, title, .. }) = &nodes[0].children[0].kind
        else {
            panic!("{nodes:?}");
        };
        assert_eq!((dest_url.as_ref(), title.as_ref()), ("https://a.b/：**字", "题：**字"));
        assert!(matches!(&nodes[1].kind, MarkdownKind::CodeBlock { info: Some(info), .. } if info == "x：**字"));
    }

    #[test]
    fn local_images_may_have_spaces_in_their_path() {
        for (source, expected) in [
            ("a\n\n![shot](/Users/a/my work/a.png)\n\nb", "a[image /Users/a/my work/a.png:shot]b"),
            ("- ![](./my work/a.JPG)", "[image ./my work/a.JPG:]"),
            ("see ![shot](/a b/a.png)", "see ![shot](/a b/a.png)"),
            ("![shot](/a b/a.txt)", "![shot](/a b/a.txt)"),
            ("![shot](//a b/a.png)", "![shot](//a b/a.png)"),
            ("`![shot](/a b/a.png)`", "<![shot](/a b/a.png)>"),
            ("![shot](/a/b.png)", "[image /a/b.png:shot]"),
        ] {
            assert_eq!(shown(source), expected);
        }
    }
}
