//! Fenced-code syntax highlighting with the oracle token palette.
//!
//! The oracle highlights with shiki's CSS-variables theme: TextMate scope rules
//! name one of nine `--shiki-token-*` colors, whose light and dark values live
//! in `ui-theme/src/styles/shiki.css`. This module tokenizes with syntect (pure
//! Rust regexes, so it runs on wasm32) over the bat grammar set and resolves
//! scopes through the same rule list, encoded as a synthetic syntect theme so
//! selector scoring follows TextMate precedence.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::OnceLock;

use dsh_client_ui_core::theme::Appearance;
use gpui::{FontStyle, FontWeight, HighlightStyle, Hsla, UnderlineStyle, px, rgb};
use syntect::highlighting::{
    Color, FontStyle as SynFontStyle, HighlightIterator, HighlightState, Highlighter,
    ScopeSelectors, StyleModifier, Theme, ThemeItem, ThemeSettings,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

/// Fences larger than this render as plain monospace text.
pub(super) const MAX_HIGHLIGHT_BYTES: usize = 64 * 1024;
const TOKENIZE_MAX_LINE_LENGTH: usize = 1000;
/// Highlighted fences kept for repaint; streaming replies re-tokenize.
const CACHE_ENTRIES: usize = 48;

/// Color slot of one token: the `--shiki-*` variable a scope rule names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Token {
    Foreground,
    Constant,
    String,
    Comment,
    Keyword,
    Parameter,
    Function,
    StringExpression,
    Punctuation,
    Link,
    JsBinding,
}

const TOKENS: [Token; 11] = [
    Token::Foreground,
    Token::Constant,
    Token::String,
    Token::Comment,
    Token::Keyword,
    Token::Parameter,
    Token::Function,
    Token::StringExpression,
    Token::Punctuation,
    Token::Link,
    Token::JsBinding,
];

/// `createCssVariablesTheme` token rules in order; `None` keeps the color.
/// Inserted, deleted and changed name variables the oracle sheet leaves
/// undefined, so they resolve to the foreground.
const RULES: &[(&str, Option<Token>, Option<SynFontStyle>)] = &[
    (
        "keyword.operator.accessor, meta.group.braces.round.function.arguments, meta.template.expression, markup.fenced_code meta.embedded.block",
        Some(Token::Foreground),
        None,
    ),
    ("emphasis", None, Some(SynFontStyle::ITALIC)),
    (
        "strong, markup.heading.markdown, markup.bold.markdown",
        None,
        Some(SynFontStyle::BOLD),
    ),
    ("markup.italic.markdown", None, Some(SynFontStyle::ITALIC)),
    (
        "meta.link.inline.markdown",
        Some(Token::Link),
        Some(SynFontStyle::UNDERLINE),
    ),
    (
        "string, markup.fenced_code, markup.inline",
        Some(Token::String),
        None,
    ),
    (
        "comment, string.quoted.docstring.multi",
        Some(Token::Comment),
        None,
    ),
    (
        "constant.numeric, constant.language, constant.other.placeholder, constant.character.format.placeholder, variable.language.this, variable.other.object, variable.other.class, variable.other.constant, meta.property-name, meta.property-value, support",
        Some(Token::Constant),
        None,
    ),
    (
        "keyword, storage.modifier, storage.type, storage.control.clojure, entity.name.function.clojure, entity.name.tag.yaml, support.function.node, support.type.property-name.json, punctuation.separator.key-value, punctuation.definition.template-expression",
        Some(Token::Keyword),
        None,
    ),
    // Sublime's Python grammar names definition parameters without the
    // `.function` segment shiki's grammar carries.
    (
        "variable.parameter.function, meta.function.parameters.python variable.parameter.python",
        Some(Token::Parameter),
        None,
    ),
    // Sublime names the type a definition declares by its kind.
    (
        "entity.name.class, entity.name.struct, entity.name.enum, entity.name.union, entity.name.trait, entity.name.interface, entity.name.impl, support.function, entity.name.type, entity.other.inherited-class, meta.function-call, meta.instance.constructor, entity.other.attribute-name, entity.name.function, constant.keyword.clojure",
        Some(Token::Function),
        None,
    ),
    (
        "entity.name.tag, string.quoted, string.regexp, string.interpolated, string.template, string.unquoted.plain.out.yaml, keyword.other.template",
        Some(Token::StringExpression),
        None,
    ),
    (
        "punctuation.definition.arguments, punctuation.definition.dict, punctuation.separator, meta.function-call.arguments",
        Some(Token::Punctuation),
        None,
    ),
    (
        "source.js meta.interpolation.js punctuation.section.interpolation",
        Some(Token::Keyword),
        None,
    ),
    (
        "source.python meta.interpolation.python punctuation.section.interpolation",
        Some(Token::Constant),
        None,
    ),
    (
        "meta.function.declaration.js meta.binding.name.js variable.parameter.function.js",
        Some(Token::Foreground),
        None,
    ),
    (
        "meta.binding.name.js variable.other.readwrite.js",
        Some(Token::JsBinding),
        None,
    ),
    (
        "markup.underline.link, punctuation.definition.metadata.markdown",
        Some(Token::Link),
        None,
    ),
    (
        "beginning.punctuation.definition.list.markdown",
        Some(Token::String),
        None,
    ),
    (
        "punctuation.definition.string.begin.markdown, punctuation.definition.string.end.markdown, string.other.link.title.markdown, string.other.link.description.markdown",
        Some(Token::Keyword),
        None,
    ),
    (
        "markup.inserted, meta.diff.header.to-file, punctuation.definition.inserted, markup.deleted, meta.diff.header.from-file, punctuation.definition.deleted, markup.changed, punctuation.definition.changed",
        Some(Token::Foreground),
        None,
    ),
];

impl Token {
    fn encode(self) -> Color {
        let index = TOKENS.iter().position(|token| *token == self).unwrap_or(0);
        Color {
            r: index as u8,
            g: 0,
            b: 0,
            a: 0xff,
        }
    }

    fn decode(color: Color) -> Self {
        TOKENS
            .get(color.r as usize)
            .copied()
            .unwrap_or(Token::Foreground)
    }

    /// `shiki.css` value of this slot; `None` is `--shiki-foreground`.
    fn color(self, appearance: Appearance) -> Option<Hsla> {
        let dark = appearance.is_dark();
        let hex = match self {
            Token::Foreground | Token::JsBinding => return None,
            Token::Constant => {
                if dark {
                    0x4dabf7
                } else {
                    0x1c7ed6
                }
            }
            Token::String => {
                if dark {
                    0x69db7c
                } else {
                    0x2f9e44
                }
            }
            Token::Comment => {
                if dark {
                    0xadb5bd
                } else {
                    0x868e96
                }
            }
            Token::Keyword => {
                if dark {
                    0xfaa2c1
                } else {
                    0xd6336c
                }
            }
            Token::Parameter => {
                if dark {
                    0xffa94d
                } else {
                    0xe8590c
                }
            }
            Token::Function => {
                if dark {
                    0xb197fc
                } else {
                    0x6741d9
                }
            }
            Token::StringExpression => {
                if dark {
                    0x8ce99a
                } else {
                    0x2b8a3e
                }
            }
            Token::Punctuation => {
                if dark {
                    0xced4da
                } else {
                    0x495057
                }
            }
            Token::Link => {
                if dark {
                    0x74c0fc
                } else {
                    0x1971c2
                }
            }
        };
        Some(rgb(hex).into())
    }
}

/// One styled byte range of a fence.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Span {
    pub(super) range: Range<usize>,
    pub(super) token: Token,
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) underline: bool,
}

impl Span {
    /// GPUI highlight for this span; `None` when it only carries the foreground.
    pub(super) fn style(&self, appearance: Appearance) -> Option<HighlightStyle> {
        let color = self.token.color(appearance);
        if color.is_none() && !self.bold && !self.italic && !self.underline {
            return None;
        }
        Some(HighlightStyle {
            color,
            font_weight: self.bold.then_some(FontWeight::BOLD),
            font_style: self.italic.then_some(FontStyle::Italic),
            underline: self.underline.then(|| UnderlineStyle {
                thickness: px(1.0),
                color,
                wavy: false,
            }),
            ..HighlightStyle::default()
        })
    }
}

struct Grammar {
    syntaxes: SyntaxSet,
    theme: Theme,
}

fn grammar() -> &'static Grammar {
    static GRAMMAR: OnceLock<Grammar> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        let scopes = RULES
            .iter()
            .filter_map(|(selector, token, font_style)| {
                Some(ThemeItem {
                    scope: ScopeSelectors::from_str(selector).ok()?,
                    style: StyleModifier {
                        foreground: token.map(Token::encode),
                        background: None,
                        font_style: *font_style,
                    },
                })
            })
            .collect();
        Grammar {
            syntaxes: two_face::syntax::extra_newlines(),
            theme: Theme {
                settings: ThemeSettings {
                    foreground: Some(Token::Foreground.encode()),
                    ..ThemeSettings::default()
                },
                scopes,
                ..Theme::default()
            },
        }
    })
}

/// Oracle fence aliases that name a grammar differently from bat.
fn syntax<'a>(set: &'a SyntaxSet, lang: &str) -> Option<&'a SyntaxReference> {
    let lang = lang.trim().to_ascii_lowercase();
    let token = match lang.as_str() {
        "shell" | "shellscript" | "console" | "zsh" | "sh" => "bash",
        "typescript" | "mts" | "cts" => "ts",
        "javascript" | "mjs" | "cjs" => "js",
        "python" | "py3" => "py",
        "rust" => "rs",
        "golang" => "go",
        "yml" => "yaml",
        // By the grammar's name: the ending "fs" alone belongs to shader code.
        "csharp" => "c#",
        "fsharp" => "f#",
        "system-verilog" => "systemverilog",
        "jsonc" | "json5" | "jsonl" | "ndjson" => "json",
        "text" | "txt" | "plain" | "plaintext" => return None,
        other => other,
    };
    set.find_syntax_by_token(token)
        .filter(|syntax| syntax.name != "Plain Text")
}

/// The tokens of the complete lines of a code, to go on from when more of it
/// comes.
#[derive(Clone)]
struct Tokenizer {
    parse: ParseState,
    state: HighlightState,
    /// Bytes of the lines read so far.
    end: usize,
    spans: Vec<Span>,
}

impl Tokenizer {
    fn new(lang: &str) -> Option<Self> {
        let grammar = grammar();
        let syntax = syntax(&grammar.syntaxes, lang)?;
        Some(Self {
            parse: ParseState::new(syntax),
            state: HighlightState::new(&Highlighter::new(&grammar.theme), ScopeStack::new()),
            end: 0,
            spans: Vec::new(),
        })
    }

    /// Read the lines of `code` after those read before; `false` when its
    /// grammar fails.
    fn read(&mut self, code: &str) -> bool {
        let grammar = grammar();
        let highlighter = Highlighter::new(&grammar.theme);
        for line in LinesWithEndings::from(&code[self.end..]) {
            let mut offset = self.end;
            self.end += line.len();
            if line.trim_end_matches(['\r', '\n']).encode_utf16().count() >= TOKENIZE_MAX_LINE_LENGTH {
                continue;
            }
            let Ok(ops) = self.parse.parse_line(line, &grammar.syntaxes) else {
                return false;
            };
            let mut follows_const = false;
            for (style, text) in HighlightIterator::new(&mut self.state, &ops, line, &highlighter) {
                let range = offset..offset + text.len();
                offset = range.end;
                let token = Token::decode(style.foreground);
                let span = Span {
                    range,
                    token: if follows_const && token == Token::JsBinding {
                        Token::Constant
                    } else {
                        token
                    },
                    bold: style.font_style.contains(SynFontStyle::BOLD),
                    italic: style.font_style.contains(SynFontStyle::ITALIC),
                    underline: style.font_style.contains(SynFontStyle::UNDERLINE),
                };
                if !text.trim().is_empty() {
                    follows_const = token == Token::Keyword && text.trim() == "const";
                }
                match self.spans.last_mut() {
                    Some(last)
                        if last.range.end == span.range.start
                            && (last.token, last.bold, last.italic, last.underline)
                                == (span.token, span.bold, span.italic, span.underline) =>
                    {
                        last.range.end = span.range.end;
                    }
                    _ => self.spans.push(span),
                }
            }
        }
        true
    }
}

/// Colors a file line by line. A copy taken between two lines goes on from
/// there.
#[derive(Clone)]
pub(super) struct Colorer(Tokenizer);

impl Colorer {
    /// `None` without a grammar for `lang`.
    pub(super) fn new(lang: &str) -> Option<Self> {
        Tokenizer::new(lang).map(Self)
    }

    /// The tokens of the next line, given with its line break; `None` when the
    /// grammar fails.
    pub(super) fn line(&mut self, line: &str) -> Option<Vec<Span>> {
        self.0.end = 0;
        self.0.spans.clear();
        self.0.read(line).then(|| std::mem::take(&mut self.0.spans))
    }
}

/// The tokens of `code`, and the tokenizer after its complete lines. `before`
/// has read lines that `code` starts with.
fn tokenize(code: &str, lang: &str, before: Option<Tokenizer>) -> Option<(Vec<Span>, Tokenizer)> {
    let mut lines = match before {
        Some(before) => before,
        None => Tokenizer::new(lang)?,
    };
    let whole = code.rfind('\n').map_or(0, |at| at + 1);
    if !lines.read(&code[..whole]) {
        return None;
    }
    let mut all = lines.clone();
    all.read(code).then_some((all.spans, lines))
}

/// The first code block of each language in the Markdown `text`.
fn first_fences(text: &str) -> Vec<(&str, String)> {
    let mut found: Vec<(&str, String)> = Vec::new();
    let mut open: Option<(&str, String)> = None;
    for line in LinesWithEndings::from(text) {
        match (line.trim().strip_prefix("```"), &mut open) {
            (Some(_), Some(_)) => found.extend(open.take()),
            (Some(lang), None) => open = Some((lang.trim(), String::new())),
            (None, Some((_, code))) => code.push_str(line),
            (None, None) => {}
        }
    }
    found.extend(open);
    let mut known = Vec::new();
    found.retain(|(lang, code)| {
        let first = !lang.is_empty() && code.len() <= MAX_HIGHLIGHT_BYTES && !known.contains(lang);
        if first {
            known.push(*lang);
        }
        first
    });
    found
}

/// Compile the grammar rules that the code blocks of the Markdown `text` use,
/// on the calling thread. The first block of a language takes over 10 ms, and
/// the threads share the compiled rules.
pub(super) fn warm(text: &str) {
    for (lang, code) in first_fences(text) {
        tokenize(&code, lang, None);
    }
}

struct Cached {
    lang: String,
    code: String,
    spans: Option<Rc<Vec<Span>>>,
    lines: Option<Tokenizer>,
}

thread_local! {
    static CACHE: RefCell<VecDeque<Cached>> = const { RefCell::new(VecDeque::new()) };
}

/// Whether `lang` names a bundled grammar.
pub(super) fn supports(lang: &str) -> bool {
    syntax(&grammar().syntaxes, lang).is_some()
}

/// Token spans of `code` in `lang`, or `None` for an unknown language or an
/// oversized fence. Results are memoized per fence text.
pub(super) fn spans(code: &str, lang: &str) -> Option<Rc<Vec<Span>>> {
    if code.len() > MAX_HIGHLIGHT_BYTES || lang.len() > MAX_HIGHLIGHT_BYTES {
        return None;
    }
    CACHE.with_borrow_mut(|cache| {
        if let Some(ix) = cache.iter().position(|known| known.lang == lang && known.code == code) {
            let known = cache.remove(ix)?;
            let spans = known.spans.clone();
            cache.push_back(known);
            return spans;
        }
        // Code that comes in continues the one before it.
        let begun = (0..cache.len())
            .filter_map(|ix| {
                let known = &cache[ix];
                let end = known.lines.as_ref()?.end;
                let lines = &known.code.as_bytes()[..end];
                (end > 0 && known.lang == lang && code.as_bytes().starts_with(lines))
                    .then_some((end, ix))
            })
            .max()
            .map(|(_, ix)| ix);
        let before = begun.and_then(|ix| cache.remove(ix)).and_then(|known| known.lines);
        while cache.len() >= CACHE_ENTRIES {
            cache.pop_front();
        }
        let (spans, lines) = tokenize(code, lang, before).unzip();
        let spans = spans.map(Rc::new);
        cache.push_back(Cached {
            lang: lang.to_owned(),
            code: code.to_owned(),
            spans: spans.clone(),
            lines,
        });
        spans
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_names_the_first_block_of_each_language() {
        let text = "a\n```rust\nfn a() {}\n```\n```\nplain\n```\n  ```rust\nfn b() {}\n  ```\n```py\nx = 1";
        assert_eq!(
            first_fences(text),
            [("rust", "fn a() {}\n".to_owned()), ("py", "x = 1".to_owned())]
        );
    }

    #[test]
    fn every_language_of_a_file_name_has_colors_or_is_known_not_to() {
        use dsh_util_code_language::units::u073c::{CODE_HIGHLIGHT_EXTENSIONS, language_for_path};
        // The bundled grammars hold none for these.
        const NONE: &[&str] = &["mdx", "powershell", "vb"];
        let missing: std::collections::BTreeSet<&str> = CODE_HIGHLIGHT_EXTENSIONS
            .iter()
            .filter_map(|ending| language_for_path(&format!("a.{ending}")))
            .filter(|lang| !NONE.contains(lang) && !supports(lang))
            .collect();
        assert!(missing.is_empty(), "no grammar for {missing:?}");
        for (lang, name) in [("csharp", "C#"), ("fsharp", "F#"), ("system-verilog", "SystemVerilog")] {
            assert_eq!(syntax(&grammar().syntaxes, lang).map(|found| found.name.as_str()), Some(name));
        }
    }

    #[test]
    fn code_that_comes_in_gets_the_tokens_of_the_whole() {
        let code = "/* a\n b */ fn main() {\n    let s = \"x\n y\"; // é\n}\n\nconst N: u8 = 1;\r\nend";
        for (end, _) in code.char_indices().chain([(code.len(), ' ')]) {
            let fresh = tokenize(&code[..end], "rust", None).unwrap().0;
            assert_eq!(*spans(&code[..end], "rust").unwrap(), fresh, "{:?}", &code[..end]);
        }
        // The five starts of the first line, and one for all that came after it.
        assert_eq!(CACHE.with_borrow(|cache| cache.len()), 6);
    }
}
