//! Native turn-tail changed-files and delivered-file cards.

use std::{rc::Rc, time::Duration};

use crate::units::u167a::foundation::{
    ActiveTheme, Locale,
    gpui::{
        AnyElement, App, Context, Entity, Render, SharedString, Timer, Window, div, prelude::*, px,
    },
    icon,
};

use super::{
    diff::{ChangesDiffState, DiffHighlighter, FileDiffView, Retry},
    host::{PresentedHostState, PresentedOpenPhase},
    locales,
    turn::PresentedPath,
    wire::{
        ChangesSummary, WorkspaceChangedFile, basename, file_extension, grouped_count,
        resolve_workspace_path,
    },
};

pub const COLLAPSED_ROWS: usize = 4;
pub const COLLAPSED_PRESENTED_COUNT: usize = 4;

pub type OpenReview = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub type LoadChangesDiff = Rc<dyn Fn(i64, usize)>;
pub type DiffStateAt = Rc<dyn Fn(i64, usize) -> Option<ChangesDiffState>>;
pub type OpenPreview = Rc<dyn Fn(String, &mut Window, &mut App)>;
pub type ReloadPresentedHost = Rc<dyn Fn(&mut Window, &mut App)>;
pub type RenderFileActions =
    Rc<dyn Fn(super::review::FileActionOwner, &mut Window, &mut App) -> AnyElement>;

/// Compact product tooltip matching the shared primitive surface.
pub struct TextTooltip(pub SharedString);

impl Render for TextTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        div()
            .rounded(px(8.0))
            .max_w(px(360.0))
            .px(px(8.0))
            .py(px(4.0))
            .text_size(px(12.0))
            .bg(palette.alias_tooltip_bg)
            .text_color(palette.alias_tooltip_label)
            .child(self.0.clone())
    }
}

/// Detailed code/configuration categories, transcribed from
/// `ui-primitives/src/code-file-types.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeFileType {
    Angular,
    C,
    Clojure,
    Cmake,
    Cpp,
    Csharp,
    Css,
    Dart,
    Docker,
    Elixir,
    Env,
    Erlang,
    Flutter,
    Git,
    Go,
    Graphql,
    Haskell,
    Ini,
    Java,
    Javascript,
    Json,
    Kotlin,
    Lua,
    Makefile,
    Node,
    ObjectiveC,
    Perl,
    Php,
    Powershell,
    Protobuf,
    Python,
    R,
    React,
    Ruby,
    Rust,
    Scala,
    Shell,
    Solidity,
    Sql,
    Svelte,
    Swift,
    Toml,
    Typescript,
    Vue,
    Wasm,
    Xml,
    Yaml,
    Zig,
}

/// File categories with distinct oracle glyphs. `Detailed` is the full-color
/// square code-icon set; the other variants use the traditional file/folder artwork.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Detailed(CodeFileType),
    Code,
    Excel,
    Folder,
    Html,
    Image,
    Markdown,
    Other,
    Pdf,
    Ppt,
    Video,
    Word,
}

fn classify_code_file_type(name: &str, extension: &str) -> Option<CodeFileType> {
    if let Some(kind) = match name {
        ".bash_profile" | ".bashrc" | ".profile" | ".zprofile" | ".zshrc" => {
            Some(CodeFileType::Shell)
        }
        ".env" => Some(CodeFileType::Env),
        ".gitattributes" | ".gitconfig" | ".gitignore" | ".gitmodules" | ".mailmap"
        | "commit_editmsg" => Some(CodeFileType::Git),
        "bsdmakefile" | "gnumakefile" | "makefile" => Some(CodeFileType::Makefile),
        "cmakelists.txt" => Some(CodeFileType::Cmake),
        "compose.yaml"
        | "compose.yml"
        | "docker-compose.yaml"
        | "docker-compose.yml"
        | "dockerfile" => Some(CodeFileType::Docker),
        "gemfile" | "guardfile" | "podfile" | "rakefile" => Some(CodeFileType::Ruby),
        "npm-shrinkwrap.json" | "package-lock.json" | "package.json" => Some(CodeFileType::Node),
        _ => None,
    } {
        return Some(kind);
    }
    if name.starts_with("dockerfile.") {
        return Some(CodeFileType::Docker);
    }
    if name.starts_with(".env.") {
        return Some(CodeFileType::Env);
    }
    for (suffix, kind) in [
        (".component.ts", CodeFileType::Angular),
        (".component.html", CodeFileType::Angular),
        (".directive.ts", CodeFileType::Angular),
        (".service.ts", CodeFileType::Angular),
        (".module.ts", CodeFileType::Angular),
        (".pipe.ts", CodeFileType::Angular),
        (".guard.ts", CodeFileType::Angular),
        (".interceptor.ts", CodeFileType::Angular),
        (".dockerfile", CodeFileType::Docker),
    ] {
        if name.ends_with(suffix) {
            return Some(kind);
        }
    }
    match extension {
        "bash" | "csh" | "fish" | "ksh" | "sh" | "tcsh" | "zsh" => Some(CodeFileType::Shell),
        "c" | "h" => Some(CodeFileType::C),
        "c++" | "cc" | "cpp" | "cxx" | "h++" | "hh" | "hpp" | "hxx" | "ipp" | "tpp" => {
            Some(CodeFileType::Cpp)
        }
        "cfg" | "ini" => Some(CodeFileType::Ini),
        "cjs" | "es6" | "js" | "mjs" => Some(CodeFileType::Javascript),
        "clj" | "cljc" | "cljs" | "edn" => Some(CodeFileType::Clojure),
        "cmake" => Some(CodeFileType::Cmake),
        "cs" | "csx" => Some(CodeFileType::Csharp),
        "css" => Some(CodeFileType::Css),
        "cts" | "mts" | "ts" => Some(CodeFileType::Typescript),
        "dart" => Some(CodeFileType::Dart),
        "dtd" | "plist" | "xml" | "xsd" | "xsl" | "xslt" => Some(CodeFileType::Xml),
        "env" => Some(CodeFileType::Env),
        "erl" | "escript" | "hrl" => Some(CodeFileType::Erlang),
        "ex" | "exs" => Some(CodeFileType::Elixir),
        "gemspec" | "rake" | "rb" => Some(CodeFileType::Ruby),
        "go" => Some(CodeFileType::Go),
        "gql" | "graphql" => Some(CodeFileType::Graphql),
        "hs" | "lhs" => Some(CodeFileType::Haskell),
        "java" => Some(CodeFileType::Java),
        "json" | "json5" | "jsonc" => Some(CodeFileType::Json),
        "jsx" | "tsx" => Some(CodeFileType::React),
        "kt" | "kts" => Some(CodeFileType::Kotlin),
        "lua" => Some(CodeFileType::Lua),
        "m" | "mm" | "pch" => Some(CodeFileType::ObjectiveC),
        "mak" | "mk" => Some(CodeFileType::Makefile),
        "node" => Some(CodeFileType::Node),
        "php" | "php3" | "php4" | "php5" | "phps" | "phtml" => Some(CodeFileType::Php),
        "pl" | "pm" | "pod" | "t" => Some(CodeFileType::Perl),
        "proto" => Some(CodeFileType::Protobuf),
        "ps1" | "psd1" | "psm1" => Some(CodeFileType::Powershell),
        "py" | "pyi" | "pyw" | "pyx" => Some(CodeFileType::Python),
        "r" | "rmd" => Some(CodeFileType::R),
        "rs" => Some(CodeFileType::Rust),
        "sc" | "scala" => Some(CodeFileType::Scala),
        "sol" => Some(CodeFileType::Solidity),
        "sql" => Some(CodeFileType::Sql),
        "svelte" => Some(CodeFileType::Svelte),
        "swift" => Some(CodeFileType::Swift),
        "toml" => Some(CodeFileType::Toml),
        "vue" => Some(CodeFileType::Vue),
        "wasm" | "wast" | "wat" => Some(CodeFileType::Wasm),
        "yaml" | "yml" => Some(CodeFileType::Yaml),
        "zig" => Some(CodeFileType::Zig),
        _ => None,
    }
}

/// Exact path classification order of the oracle: detailed code filenames,
/// prefixes, suffixes, and extensions first; then traditional document/media rules.
pub fn classify_file_type(path: &str) -> FileType {
    let name = basename(path).to_ascii_lowercase();
    let extension = file_extension(&name).to_ascii_lowercase();
    if let Some(kind) = classify_code_file_type(&name, &extension) {
        return FileType::Detailed(kind);
    }
    if matches!(name.as_str(), "changelog" | "contributing" | "readme") {
        return FileType::Markdown;
    }
    match extension.as_str() {
        "scss" | "sass" | "less" | "astro" | "bat" | "cmd" => FileType::Code,
        "csv" | "tsv" | "xls" | "xlsx" | "xlsm" | "xlsb" | "xlt" | "xltx" | "xltm" | "ods"
        | "ots" | "fods" | "numbers" => FileType::Excel,
        "html" | "htm" => FileType::Html,
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "avif" | "bmp" | "ico" | "tif"
        | "tiff" | "heic" | "heif" => FileType::Image,
        "md" | "mdx" | "markdown" => FileType::Markdown,
        "pdf" => FileType::Pdf,
        "ppt" | "pptx" | "key" => FileType::Ppt,
        "mp4" | "mov" | "m4v" | "webm" | "mkv" | "avi" | "mpg" | "mpeg" => FileType::Video,
        "doc" | "docx" | "rtf" | "odt" | "pages" => FileType::Word,
        _ => FileType::Other,
    }
}

fn detailed_file_color(kind: CodeFileType) -> crate::units::u167a::foundation::gpui::Rgba {
    use crate::units::u167a::foundation::gpui::rgb;
    match kind {
        CodeFileType::Angular => rgb(0xdd0031),
        CodeFileType::C | CodeFileType::Cmake => rgb(0x659ad2),
        CodeFileType::Clojure => rgb(0x63b132),
        CodeFileType::Cpp => rgb(0x00599c),
        CodeFileType::Csharp => rgb(0x68217a),
        CodeFileType::Css => rgb(0x1572b6),
        CodeFileType::Dart | CodeFileType::Flutter => rgb(0x0175c2),
        CodeFileType::Docker => rgb(0x1d63ed),
        CodeFileType::Elixir => rgb(0x6e4a7e),
        CodeFileType::Env | CodeFileType::Ini | CodeFileType::Makefile => rgb(0x6d8086),
        CodeFileType::Erlang => rgb(0xa90533),
        CodeFileType::Git => rgb(0xf03c2e),
        CodeFileType::Go => rgb(0x00add8),
        CodeFileType::Graphql => rgb(0xe535ab),
        CodeFileType::Haskell => rgb(0x5e5086),
        CodeFileType::Java => rgb(0xea2d2e),
        CodeFileType::Javascript | CodeFileType::Node => rgb(0xf7df1e),
        CodeFileType::Json => rgb(0x8bc07c),
        CodeFileType::Kotlin => rgb(0x7f52ff),
        CodeFileType::Lua => rgb(0x000080),
        CodeFileType::ObjectiveC => rgb(0x438eff),
        CodeFileType::Perl => rgb(0x004065),
        CodeFileType::Php => rgb(0x777bb4),
        CodeFileType::Powershell => rgb(0x5391fe),
        CodeFileType::Protobuf => rgb(0x4285f4),
        CodeFileType::Python => rgb(0x3776ab),
        CodeFileType::R => rgb(0x276dc3),
        CodeFileType::React => rgb(0x00d8ff),
        CodeFileType::Ruby => rgb(0xcc342d),
        CodeFileType::Rust => rgb(0x2b2b2b),
        CodeFileType::Scala => rgb(0xdc322f),
        CodeFileType::Shell => rgb(0x303642),
        CodeFileType::Solidity => rgb(0x363636),
        CodeFileType::Sql => rgb(0x336791),
        CodeFileType::Svelte => rgb(0xff3e00),
        CodeFileType::Swift => rgb(0xf05138),
        CodeFileType::Toml => rgb(0x9c4121),
        CodeFileType::Typescript => rgb(0x007acc),
        CodeFileType::Vue => rgb(0x41b883),
        CodeFileType::Wasm => rgb(0x654ff0),
        CodeFileType::Xml => rgb(0x005fad),
        CodeFileType::Yaml => rgb(0xcb171e),
        CodeFileType::Zig => rgb(0xe18a00),
    }
}

fn detailed_file_label(kind: CodeFileType) -> &'static str {
    match kind {
        CodeFileType::Angular => "A",
        CodeFileType::C => "C",
        CodeFileType::Clojure => "Cj",
        CodeFileType::Cmake => "CM",
        CodeFileType::Cpp => "C++",
        CodeFileType::Csharp => "C#",
        CodeFileType::Css => "CSS",
        CodeFileType::Dart => "D",
        CodeFileType::Docker => "Dk",
        CodeFileType::Elixir => "Ex",
        CodeFileType::Env => "ENV",
        CodeFileType::Erlang => "Er",
        CodeFileType::Flutter => "Fl",
        CodeFileType::Git => "Git",
        CodeFileType::Go => "Go",
        CodeFileType::Graphql => "GQ",
        CodeFileType::Haskell => "Hs",
        CodeFileType::Ini => "INI",
        CodeFileType::Java => "J",
        CodeFileType::Javascript => "JS",
        CodeFileType::Json => "{}",
        CodeFileType::Kotlin => "Kt",
        CodeFileType::Lua => "Lua",
        CodeFileType::Makefile => "Mk",
        CodeFileType::Node => "N",
        CodeFileType::ObjectiveC => "OC",
        CodeFileType::Perl => "Pl",
        CodeFileType::Php => "PHP",
        CodeFileType::Powershell => "PS",
        CodeFileType::Protobuf => "Pb",
        CodeFileType::Python => "Py",
        CodeFileType::R => "R",
        CodeFileType::React => "⚛",
        CodeFileType::Ruby => "Rb",
        CodeFileType::Rust => "Rs",
        CodeFileType::Scala => "Sc",
        CodeFileType::Shell => "$",
        CodeFileType::Solidity => "Sol",
        CodeFileType::Sql => "SQL",
        CodeFileType::Svelte => "Sv",
        CodeFileType::Swift => "Sw",
        CodeFileType::Toml => "T",
        CodeFileType::Typescript => "TS",
        CodeFileType::Vue => "V",
        CodeFileType::Wasm => "Wa",
        CodeFileType::Xml => "XML",
        CodeFileType::Yaml => "Y",
        CodeFileType::Zig => "Zig",
    }
}

fn file_type_color(kind: FileType, cx: &App) -> crate::units::u167a::foundation::gpui::Rgba {
    let p = cx.theme().palette;
    match kind {
        FileType::Detailed(kind) => detailed_file_color(kind),
        FileType::Code | FileType::Html | FileType::Markdown => p.static_deepseek_500,
        FileType::Excel => p.static_green_500,
        FileType::Folder => p.static_amber_400,
        FileType::Image | FileType::Video => crate::units::u167a::foundation::gpui::rgb(0x8b76f6),
        FileType::Pdf => p.static_red_600,
        FileType::Ppt => p.static_amber_500,
        FileType::Word => p.static_deepseek_450,
        FileType::Other => p.static_neutral_bluish_300,
    }
}

fn file_type_icon(path: &str, size: f32, cx: &App) -> AnyElement {
    let kind = classify_file_type(path);
    let color = file_type_color(kind, cx);
    if let FileType::Detailed(detailed) = kind {
        return div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(size))
            .rounded(px(size * 4.0 / 20.0))
            .bg(color)
            .text_color(crate::units::u167a::foundation::gpui::rgb(0xffffff))
            .font_weight(crate::units::u167a::foundation::gpui::FontWeight::BOLD)
            .text_size(px(size * 0.34))
            .line_height(px(size * 0.5))
            .child(detailed_file_label(detailed))
            .into_any_element();
    }
    let glyph = match kind {
        FileType::Code | FileType::Html | FileType::Markdown => "code-outline",
        FileType::Folder => "folder-close",
        _ => "deliver-doc",
    };
    icon(glyph).size(size).color(color).into_any_element()
}

fn count_pair(added: i64, deleted: i64, locale: Locale, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .gap(px(6.0))
        .child(
            div()
                .text_color(p.alias_state_success_primary)
                .child(locales::tr(
                    locale,
                    "changes.added",
                    &[("count", grouped_count(added))],
                )),
        )
        .child(
            div()
                .text_color(p.alias_state_error_primary)
                .child(locales::tr(
                    locale,
                    "changes.deleted",
                    &[("count", grouped_count(deleted))],
                )),
        )
        .into_any_element()
}

fn file_counts(file: &WorkspaceChangedFile, locale: Locale, cx: &App) -> AnyElement {
    if file.binary {
        return div()
            .child(locales::message(locale, "changes.binary"))
            .into_any_element();
    }
    if file.oversized {
        return div()
            .child(locales::message(locale, "changes.oversized"))
            .into_any_element();
    }
    count_pair(file.added, file.deleted, locale, cx)
}

/// The changed-files card. Hovering a header/row for 500ms opens its native
/// preview overlay; moving away cancels dwell or dismisses the card.
pub struct ChangedFilesCard {
    pub seq: i64,
    pub summary: ChangesSummary,
    pub locale: Locale,
    expanded: bool,
    preview_index: Option<usize>,
    preview_generation: u64,
    preview_entity: Option<Entity<FileDiffView>>,
    preview_entity_index: Option<usize>,
    header_hovered: bool,
    open_review: OpenReview,
    load_diff: LoadChangesDiff,
    diff_state: DiffStateAt,
    highlighter: Option<DiffHighlighter>,
}

impl ChangedFilesCard {
    pub fn new(
        seq: i64,
        summary: ChangesSummary,
        locale: Locale,
        open_review: OpenReview,
        load_diff: LoadChangesDiff,
        diff_state: DiffStateAt,
        highlighter: Option<DiffHighlighter>,
    ) -> Self {
        Self {
            seq,
            summary,
            locale,
            expanded: false,
            preview_index: None,
            preview_generation: 0,
            preview_entity: None,
            preview_entity_index: None,
            header_hovered: false,
            open_review,
            load_diff,
            diff_state,
            highlighter,
        }
    }

    fn arm_preview(&mut self, index: usize, cx: &mut Context<Self>) {
        self.preview_generation = self.preview_generation.wrapping_add(1);
        let generation = self.preview_generation;
        let load = self.load_diff.clone();
        let seq = self.seq;
        cx.spawn(async move |this, cx| {
            Timer::after(Duration::from_millis(500)).await;
            let _ = this.update(cx, |card, cx| {
                if card.preview_generation == generation {
                    card.preview_index = Some(index);
                    load(seq, index);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn cancel_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_generation = self.preview_generation.wrapping_add(1);
        if self.preview_index.take().is_some() {
            cx.notify();
        }
    }

    fn set_header_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.header_hovered != hovered {
            self.header_hovered = hovered;
            cx.notify();
        }
    }
}

impl Render for ChangedFilesCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let ty = theme.typography.clone();
        let locale = self.locale;
        let single = (self.summary.total == 1)
            .then(|| self.summary.files.first())
            .flatten();
        let foldable = self.summary.files.len() > COLLAPSED_ROWS;
        let rows = if foldable && !self.expanded {
            &self.summary.files[..COLLAPSED_ROWS.min(self.summary.files.len())]
        } else {
            self.summary.files.as_slice()
        };
        let title = if let Some(file) = single {
            locales::tr(
                locale,
                "changes.singleTitle",
                &[("name", basename(&file.path).to_owned())],
            )
        } else {
            locales::tr(
                locale,
                "changes.title",
                &[("count", self.summary.total.to_string())],
            )
        };
        let stat = single.map_or_else(
            || count_pair(self.summary.added, self.summary.deleted, locale, cx),
            |file| file_counts(file, locale, cx),
        );
        let open_review = self.open_review.clone();
        let mut header = div()
            .id("changed-files-header")
            .flex()
            .items_center()
            .gap(px(10.0))
            .w_full()
            .min_w_0()
            .h(px(60.0))
            .px(px(10.0))
            .py(px(8.0))
            .bg(p.alias_card_fill)
            .cursor_pointer()
            .hover(move |s| s.bg(p.alias_card_fill_hover))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(40.0))
                    .rounded(px(10.0))
                    .border(px(0.5))
                    .border_color(p.alias_border_l1)
                    .bg(p.alias_card_tile_fill)
                    .child(if single.is_some() {
                        file_type_icon(&single.expect("single checked").path, 20.0, cx)
                            .into_any_element()
                    } else {
                        icon("code-outline")
                            .size(20.0)
                            .color(p.alias_brand_primary)
                            .into_any_element()
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.0))
                            .font_weight(crate::units::u167a::foundation::gpui::FontWeight::MEDIUM)
                            .line_height(px(20.0))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .text_size(px(10.0))
                            .line_height(px(16.0))
                            .font_family(ty.code_family.clone())
                            .text_color(p.alias_label_tertiary)
                            .child(if self.header_hovered {
                                div()
                                    .child(locales::message(locale, "presented.preview"))
                                    .into_any_element()
                            } else {
                                stat
                            }),
                    ),
            )
            .on_click(move |_, window, cx| open_review(0, window, cx));
        let single_header = single.is_some();
        header = header.on_hover(cx.listener(move |this, over: &bool, window, cx| {
            this.set_header_hovered(*over, cx);
            if single_header {
                if *over {
                    this.arm_preview(0, cx);
                } else {
                    this.cancel_preview(cx);
                }
            }
            let _ = window;
        }));
        let mut card = div()
            .relative()
            .flex()
            .flex_col()
            .min_w_0()
            .mt(px(4.0))
            .overflow_hidden()
            .border(px(0.5))
            .border_color(if single.is_some() {
                p.alias_border_l1
            } else {
                p.alias_border_l2
            })
            .rounded(px(16.0))
            .bg(p.alias_bg_layer_1)
            .text_color(p.alias_label_primary)
            .font_family(ty.text_family.clone())
            .child(header);
        if single.is_none() {
            let mut list = div()
                .flex()
                .flex_col()
                .border_t(px(0.5))
                .border_color(p.alias_border_l2);
            for (index, file) in rows.iter().enumerate() {
                let open_review = self.open_review.clone();
                list = list.child(
                    div()
                        .id(("changed-file-row", index))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .w_full()
                        .min_w_0()
                        .min_h(px(24.0))
                        .pl(px(14.0))
                        .pr(px(18.0))
                        .py(px(7.0))
                        .text_size(px(11.0))
                        .line_height(px(18.0))
                        .font_family(ty.code_family.clone())
                        .text_color(p.alias_label_tertiary)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_family(ty.text_family.clone())
                                .text_size(px(12.0))
                                .child(file.display.clone()),
                        )
                        .child(file_counts(file, locale, cx))
                        .on_click(move |_, window, cx| open_review(index, window, cx))
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            if *over {
                                this.arm_preview(index, cx);
                            } else {
                                this.cancel_preview(cx);
                            }
                        })),
                );
            }
            card = card.child(list);
        }
        if foldable {
            let expanded = self.expanded;
            card = card.child(
                div()
                    .id("changed-files-toggle")
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .w_full()
                    .pl(px(14.0))
                    .pr(px(18.0))
                    .py(px(10.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .child(if expanded {
                        locales::message(locale, "changes.collapse").to_owned()
                    } else {
                        locales::tr(
                            locale,
                            "changes.all",
                            &[("count", self.summary.files.len().to_string())],
                        )
                    })
                    .child(
                        icon(if expanded {
                            "chevron-up-outline"
                        } else {
                            "chevron-down-outline"
                        })
                        .size(14.0),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.expanded = !this.expanded;
                        cx.notify();
                    })),
            );
        }
        if let Some(index) = self.preview_index {
            let file = &self.summary.files[index.min(self.summary.files.len().saturating_sub(1))];
            let display = resolve_workspace_path(Some(&self.summary.cwd), &file.path);
            let state = (self.diff_state)(self.seq, index);
            let retry: Retry = {
                let load = self.load_diff.clone();
                let seq = self.seq;
                Rc::new(move |_, _| load(seq, index))
            };
            if self.preview_entity_index != Some(index) || self.preview_entity.is_none() {
                self.preview_entity = Some(cx.new(|_| {
                    FileDiffView::new(
                        state.clone(),
                        false,
                        false,
                        retry,
                        locale,
                        self.highlighter.clone(),
                    )
                }));
                self.preview_entity_index = Some(index);
            }
            let preview_entity = self
                .preview_entity
                .as_ref()
                .expect("preview entity initialized")
                .clone();
            preview_entity.update(cx, |view, cx| view.set_state(state, cx));
            let mut preview = div()
                .id("changed-file-hover-preview")
                .absolute()
                .left(px(24.0))
                .right(px(24.0))
                .top(px(68.0))
                .max_h(px(420.0))
                .overflow_hidden()
                .rounded(px(16.0))
                .bg(p.alias_bg_layer_1)
                .shadow(cx.theme().elevation_panel(p.alias_border_l2))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.0))
                        .h(px(38.0))
                        .pl(px(8.0))
                        .pr(px(6.0))
                        .border_b(px(0.5))
                        .border_color(p.alias_border_l3)
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .font_family(ty.code_family.clone())
                                .text_size(px(12.0))
                                .line_height(px(20.0))
                                .text_color(p.alias_label_tertiary)
                                .child(display),
                        ),
                )
                .child(preview_entity);
            preview = preview.on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !*over {
                    this.cancel_preview(cx);
                }
            }));
            card =
                card.child(crate::units::u167a::foundation::gpui::deferred(preview).priority(20));
        }
        card
    }
}

fn card_description(description: Option<&str>, fallback: String) -> String {
    let Some(description) = description else {
        return fallback;
    };
    let mut text = description.to_owned();
    for (open, close) in [('(', ')'), ('（', '）')] {
        let end = text.trim_end();
        let Some(close_at) = end.rfind(close) else {
            continue;
        };
        if close_at != end.len() - close.len_utf8() {
            continue;
        }
        let before_close = &end[..close_at];
        let Some(open_at) = before_close.rfind(open) else {
            continue;
        };
        let inside = &before_close[open_at + open.len_utf8()..];
        if inside.contains(open) || inside.contains(close) {
            continue;
        }
        text = before_close[..open_at].trim_end().to_owned();
        break;
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        fallback
    } else {
        trimmed.to_owned()
    }
}

pub struct DeliveredFilesCard {
    pub files: Vec<PresentedPath>,
    pub session_id: String,
    pub cwd: Option<String>,
    pub host: PresentedHostState,
    pub phases: std::collections::HashMap<String, PresentedOpenPhase>,
    pub locale: Locale,
    expanded: bool,
    hovered_file: Option<(i64, i64)>,
    open_preview: OpenPreview,
    reload_host: Option<ReloadPresentedHost>,
    render_actions: Option<RenderFileActions>,
}

impl DeliveredFilesCard {
    pub fn new(
        files: Vec<PresentedPath>,
        session_id: String,
        cwd: Option<String>,
        host: PresentedHostState,
        phases: std::collections::HashMap<String, PresentedOpenPhase>,
        locale: Locale,
        open_preview: OpenPreview,
        render_actions: Option<RenderFileActions>,
    ) -> Self {
        Self {
            files,
            session_id,
            cwd,
            host,
            phases,
            locale,
            expanded: false,
            hovered_file: None,
            open_preview,
            reload_host: None,
            render_actions,
        }
    }

    pub fn with_reload_host(mut self, reload: Option<ReloadPresentedHost>) -> Self {
        self.reload_host = reload;
        self
    }
}

impl Render for DeliveredFilesCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let ty = theme.typography.clone();
        let locale = self.locale;
        let mut root = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .min_w_0()
            .mt(px(4.0))
            .font_family(ty.text_family.clone());
        if matches!(self.host, PresentedHostState::Error) {
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_secondary)
                    .child(locales::message(locale, "presented.hostError"))
                    .when_some(self.reload_host.clone(), |row, reload| {
                        row.child(
                            div()
                                .id("presented-host-retry")
                                .px(px(10.0))
                                .py(px(3.0))
                                .rounded(px(8.0))
                                .bg(p.alias_interactive_bg_hover)
                                .cursor_pointer()
                                .child(locales::message(locale, "presented.retry"))
                                .on_click(move |_, window, cx| reload(window, cx)),
                        )
                    }),
            );
        } else if matches!(&self.host, PresentedHostState::Host(host) if !host.available) {
            root = root.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_secondary)
                    .child(locales::message(locale, "presented.unavailable")),
            );
        }
        let collapsible = self.files.len() > COLLAPSED_PRESENTED_COUNT;
        let files = if collapsible && !self.expanded {
            &self.files[..COLLAPSED_PRESENTED_COUNT]
        } else {
            self.files.as_slice()
        };
        let mut grid = div()
            .grid()
            .grid_cols(if self.files.len() == 1 { 1 } else { 2 })
            .gap(px(10.0))
            .min_w_0();
        for file in files {
            let url = super::wire::presented_file_url(&self.session_id, file.seq, file.index);
            let phase = self.phases.get(&url).copied();
            let name = basename(&file.path).to_owned();
            let extension = file_extension(&name).to_uppercase();
            let metadata = if extension.is_empty() {
                locales::message(locale, "presented.file").to_owned()
            } else {
                extension
            };
            let host_manager = match &self.host {
                PresentedHostState::Host(host) => host.file_manager,
                _ => None,
            };
            let status = if phase.is_none() {
                card_description(file.description.as_deref(), metadata)
            } else {
                let key = match (phase, host_manager) {
                    (Some(PresentedOpenPhase::Opening), _) => "presented.opening",
                    (
                        Some(PresentedOpenPhase::Revealing),
                        Some(super::wire::FileManager::Directory) | None,
                    ) => "presented.directoryOpening",
                    (Some(PresentedOpenPhase::Revealing), _) => "presented.revealing",
                    (Some(PresentedOpenPhase::Error), _) => "presented.error",
                    (
                        Some(PresentedOpenPhase::RevealError),
                        Some(super::wire::FileManager::Directory) | None,
                    ) => "presented.directoryError",
                    (Some(PresentedOpenPhase::RevealError), _) => "presented.revealError",
                    (Some(PresentedOpenPhase::NativeUnavailable), _) => {
                        "presented.nativeUnavailable"
                    }
                    (None, _) => unreachable!(),
                };
                locales::message(locale, key).to_owned()
            };
            let resolved = resolve_workspace_path(self.cwd.as_deref(), &file.path);
            let open_preview = self.open_preview.clone();
            let preview_path = file.path.clone();
            let error = matches!(
                phase,
                Some(
                    PresentedOpenPhase::Error
                        | PresentedOpenPhase::RevealError
                        | PresentedOpenPhase::NativeUnavailable
                )
            );
            let actions_el = self.render_actions.as_ref().map(|render_actions| {
                let owner = super::review::FileActionOwner {
                    action_url: url,
                    available: matches!(&self.host, PresentedHostState::Host(host) if host.available),
                    pending: matches!(
                        phase,
                        Some(PresentedOpenPhase::Opening | PresentedOpenPhase::Revealing)
                    ),
                };
                render_actions(owner, _window, cx)
            });
            let hovered = self.hovered_file == Some((file.seq, file.index));
            let description_text = if phase.is_none() && hovered {
                locales::message(locale, "presented.preview").to_owned()
            } else {
                status
            };
            let file_key = (file.seq, file.index);
            let card = div()
                .id(("presented-file", (file.seq * 1_000_000 + file.index) as u64))
                .relative()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w_0()
                .h(px(60.0))
                .px(px(10.0))
                .py(px(8.0))
                .overflow_hidden()
                .border(px(0.5))
                .border_color(p.alias_border_l1)
                .rounded(px(16.0))
                .bg(p.alias_card_fill)
                .cursor_pointer()
                .hover(move |s| s.bg(p.alias_card_fill_hover))
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(40.0))
                        .rounded(px(10.0))
                        .border(px(0.5))
                        .border_color(p.alias_border_l1)
                        .bg(p.alias_card_tile_fill)
                        .text_color(p.alias_link)
                        .child(file_type_icon(&file.path, 20.0, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .flex_col()
                                .justify_center()
                                .gap(px(2.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(13.0))
                                        .font_weight(crate::units::u167a::foundation::gpui::FontWeight::MEDIUM)
                                        .line_height(px(20.0))
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(10.0))
                                        .line_height(px(16.0))
                                        .text_color(if error { p.alias_state_error_primary } else { p.alias_label_tertiary })
                                        .child(description_text),
                                ),
                        )
                        .when_some(actions_el, |body, actions| {
                            body.child(div().flex_none().child(actions))
                        }),
                )
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    let next = if *over { Some(file_key) } else { None };
                    if this.hovered_file != next {
                        this.hovered_file = next;
                        cx.notify();
                    }
                }))
                .on_click(move |_, window, cx| open_preview(preview_path.clone(), window, cx));
            let tooltip_path: SharedString = resolved.clone().into();
            let card =
                card.tooltip(move |_, cx| cx.new(|_| TextTooltip(tooltip_path.clone())).into());
            grid = grid.child(card);
        }
        root = root.child(grid);
        if collapsible {
            let expanded = self.expanded;
            root = root.child(
                div()
                    .id("presented-toggle")
                    .mx_auto()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(11.0))
                    .py(px(1.0))
                    .rounded(px(8.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .child(if expanded {
                        locales::message(locale, "presented.collapse").to_owned()
                    } else {
                        locales::tr(
                            locale,
                            "presented.all",
                            &[("count", self.files.len().to_string())],
                        )
                    })
                    .child(
                        icon(if expanded {
                            "chevron-up-outline"
                        } else {
                            "chevron-down-outline"
                        })
                        .size(14.0),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.expanded = !this.expanded;
                        cx.notify();
                    })),
            );
        }
        root
    }
}

/// Composite turn-tail: changed-files card first when its served summary lists
/// files, then declared deliveries. The integration updates it from the stores.
pub struct DeliverablesTailView {
    pub changes: Option<(i64, Entity<ChangedFilesCard>)>,
    pub delivered: Option<Entity<DeliveredFilesCard>>,
}

impl Render for DeliverablesTailView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .when_some(
                self.changes.as_ref().map(|(_, card)| card.clone()),
                |d, card| d.child(card),
            )
            .when_some(
                self.delivered.as_ref().map(|card| card.clone()),
                |d, card| d.child(card),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_types_match_traditional_oracle_rules() {
        assert_eq!(classify_file_type("x/README"), FileType::Markdown);
        assert_eq!(classify_file_type("x/book.xlsx"), FileType::Excel);
        assert_eq!(classify_file_type("x/page.HTM"), FileType::Html);
        assert_eq!(classify_file_type("x/photo.heic"), FileType::Image);
        assert_eq!(
            classify_file_type("x/main.rs"),
            FileType::Detailed(CodeFileType::Rust)
        );
        assert_eq!(
            classify_file_type("x/index.tsx"),
            FileType::Detailed(CodeFileType::React)
        );
        assert_eq!(
            classify_file_type("x/app.component.ts"),
            FileType::Detailed(CodeFileType::Angular)
        );
        assert_eq!(
            classify_file_type("x/Dockerfile.web"),
            FileType::Detailed(CodeFileType::Docker)
        );
        assert_eq!(
            classify_file_type(".env.production"),
            FileType::Detailed(CodeFileType::Env)
        );
        assert_eq!(
            classify_file_type("x/package.json"),
            FileType::Detailed(CodeFileType::Node)
        );
        assert_eq!(classify_file_type("x/unknown"), FileType::Other);
    }

    #[test]
    fn descriptions_drop_one_trailing_parenthetical() {
        assert_eq!(
            card_description(Some("Report (final)"), "PDF".into()),
            "Report"
        );
        assert_eq!(card_description(Some("（中文）"), "PDF".into()), "PDF");
        assert_eq!(card_description(None, "PDF".into()), "PDF");
        assert_eq!(
            card_description(Some("Report (a) (final)"), "PDF".into()),
            "Report (a)"
        );
        assert_eq!(
            card_description(Some("季度总结（PDF）"), "PDF".into()),
            "季度总结"
        );
    }
}
