//! Lexical scan of plugin client JavaScript: registrations, definitions and
//! the browser mechanisms the code reached from each registration uses.
//!
//! This is a heuristic, not a parser: strings, comments and template literals
//! are blanked so brackets can be balanced, and identifiers resolve to the
//! nearest earlier definition of the same name.

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::Regex;

use super::{JscShim, ShellRegion, Signal};

/// Anchors the native composer seat provides to plugin code as stand-ins.
pub(super) const HOSTED_ANCHORS: [&str; 4] = [
    "data-composer-seat",
    "data-composer-input",
    "data-conversation-scroll",
    "data-input-scroll",
];

/// The most definitions one registration may pull in.
const MAX_REACHED: usize = 512;

macro_rules! pattern {
    ($name:ident, $source:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($source).expect("valid pattern"));
    };
}

pattern!(
    REGISTRATION,
    r#"(?:\bslots|\bget\s*\(\s*['"`]\s*['"`]\s*\))\s*[?!]?\s*\.\s*(inject|register)\s*\("#
);
// An injection through a service kept under another name.
pattern!(RENAMED_INJECTION, r#"\.\s*inject\s*\(\s*['"`]"#);
pattern!(LEADING_NAME, r"^\s*([A-Za-z_$][\w$]*)\s*(?:,|$)");
pattern!(NAME_REFERENCE, r"\bname\s*:\s*([A-Za-z_$][\w$]*)\s*[,}]");
pattern!(LEADING_LITERAL, r#"^\s*(['"`])([A-Za-z0-9_.:\-]+)['"`]"#);
pattern!(NAME_FIELD, r#"\bname\s*:\s*['"`]([A-Za-z0-9_.:\-]+)['"`]"#);
pattern!(DECLARATION_FIELD, r"\b(?:children|kind|scope)\s*:");
pattern!(FUNCTION, r"\bfunction\s*\*?\s*([A-Za-z_$][\w$]*)\s*\(");
pattern!(BINDING, r"\b(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=");
pattern!(CLASS, r"\bclass\s+([A-Za-z_$][\w$]*)[^{;]*\{");
pattern!(IDENT, r"[A-Za-z_$][\w$]*");
pattern!(WORD, r"^[A-Za-z_$][\w$]*$");
pattern!(
    FUNCTION_HEAD,
    r"^(?:(?:const|let|var)\s+[A-Za-z_$][\w$]*\s*=\s*(?:async\s*)?(?:function\s*\*?\s*(?:[A-Za-z_$][\w$]*\s*)?)?|function\s*\*?\s*[A-Za-z_$][\w$]*\s*)\("
);
pattern!(
    HOST_QUERY,
    r"\bdocument\s*\.\s*(querySelectorAll|querySelector|getElementById|getElementsByClassName|getElementsByTagName|getElementsByName|elementsFromPoint|elementFromPoint)\s*\("
);
pattern!(
    BODY_MOUNT,
    r"\bdocument\s*\.\s*(?:body|documentElement)\s*\.\s*(?:append|appendChild|prepend|insertBefore|insertAdjacentElement|insertAdjacentHTML|replaceChildren)\s*\("
);
pattern!(PORTAL, r"\bcreatePortal\s*\(");
pattern!(ELEMENT, r"\b(?:createElement|jsxs?|jsxDEV|h)\s*\(");
pattern!(JSX_ELEMENT, r"<(canvas|iframe|video|audio)\b");
pattern!(CONTEXT, r"\bgetContext\s*\(");
pattern!(
    OWN_ID,
    r#"(?:\.id\s*=|\bid\s*:|\bid=)\s*\{?\s*['"`]([A-Za-z0-9_\-]+)['"`]"#
);
pattern!(BODY_REFERENCE, r"\bdocument\s*\.\s*body\b");
pattern!(
    HOST_ASSIGNMENT,
    r"(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=\s*$"
);
pattern!(
    DESTRUCTIVE_METHOD,
    r"\b([A-Za-z_$][\w$]*)\s*\.\s*(?:remove|replaceWith|replaceChildren|replaceChild|removeChild|insertBefore)\s*\("
);
pattern!(
    DESTRUCTIVE_ASSIGNMENT,
    r"\b([A-Za-z_$][\w$]*)\s*\.\s*(?:innerHTML|outerHTML|textContent)\s*="
);
pattern!(
    HOST_STYLE_WRITE,
    r"\b([A-Za-z_$][\w$]*)\s*\.\s*(?:style\s*\.\s*[A-Za-z_$]|className\s*=)"
);
pattern!(
    CONTENTEDITABLE_HIJACK,
    r"(?:contenteditable|data-lexical-editor)"
);
pattern!(WEB_STORAGE, r"\b(?:localStorage|sessionStorage)\b");
pattern!(
    STYLE_CREATION,
    r#"(?:createElement|jsxs?|jsxDEV|h)\s*\(\s*['"`]style['"`]"#
);
pattern!(CSS_BLOCK, r"([^{}]+)\{([^{}]*)\}");

/// One registration found in the source.
pub(crate) struct Registration {
    pub slot: String,
    /// Whether an injection names the slot, not a registration on its own.
    pub injected: bool,
    pub declared: bool,
    pub span: (usize, usize),
}

/// What a name in a helper stands for.
enum Passed {
    /// It is no parameter of a function around it.
    NoParameter,
    /// Some call passes what the scan cannot read, or is out of sight.
    Unread,
    Strings(Vec<String>),
}

/// What a set of code ranges does to the browser page.
#[derive(Default)]
pub(crate) struct Findings {
    pub signals: BTreeSet<Signal>,
    pub selectors: BTreeSet<String>,
    /// Literal selectors of composer anchors the native seats provide.
    pub anchors: BTreeSet<String>,
    /// Regions whose host chrome this code destructively mutates or restyles.
    pub mutated_regions: BTreeSet<ShellRegion>,
    /// Browser patterns a JSC shim can absorb without WebKit.
    pub jsc_shims: BTreeSet<JscShim>,
}

pub(crate) struct Source<'a> {
    pub(super) raw: &'a str,
    pub(super) code: String,
    /// The contents of every string and template.
    pub(super) literals: Vec<(usize, usize)>,
    definitions: HashMap<&'a str, Vec<(usize, usize)>>,
    pub(super) own_ids: BTreeSet<String>,
}

impl<'a> Source<'a> {
    pub fn new(raw: &'a str) -> Self {
        let (code, literals) = blank(raw);
        let mut definitions: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
        let bytes = code.as_bytes();
        for capture in FUNCTION.captures_iter(&code) {
            let whole = capture.get(0).expect("match");
            let params = whole.end() - 1;
            let after = close(bytes, params);
            let Some(body) = next_brace(bytes, after) else {
                continue;
            };
            let name = capture.get(1).expect("name");
            definitions
                .entry(&raw[name.start()..name.end()])
                .or_default()
                .push((whole.start(), close(bytes, body)));
        }
        for capture in BINDING.captures_iter(&code) {
            let whole = capture.get(0).expect("match");
            let name = capture.get(1).expect("name");
            definitions
                .entry(&raw[name.start()..name.end()])
                .or_default()
                .push((whole.start(), expression_end(bytes, whole.end())));
        }
        for capture in CLASS.captures_iter(&code) {
            let whole = capture.get(0).expect("match");
            let name = capture.get(1).expect("name");
            definitions
                .entry(&raw[name.start()..name.end()])
                .or_default()
                .push((whole.start(), close(bytes, whole.end() - 1)));
        }
        for spans in definitions.values_mut() {
            spans.sort_unstable();
        }
        let own_ids = OWN_ID
            .captures_iter(raw)
            .map(|capture| capture[1].to_owned())
            .collect();
        Self {
            raw,
            code,
            literals,
            definitions,
            own_ids,
        }
    }

    /// Slot injections and named slot declarations. A registration nested in
    /// an injection is that injection's entry, not a slot of its own.
    pub fn registrations(&self) -> Vec<Registration> {
        let bytes = self.code.as_bytes();
        let mut found: Vec<Registration> = Vec::new();
        let mut calls = self.registration_calls();
        for call in RENAMED_INJECTION.find_iter(&self.code) {
            let open = call.start() + call.as_str().find('(').expect("bracket");
            let slot = self.string_at(open + 1).unwrap_or_default();
            if shell_slot(&slot) && !calls.iter().any(|known| known.1 == open) {
                calls.push((true, open, close(bytes, open)));
            }
        }
        calls.sort_by_key(|call| !call.0);
        for (inject, open, end) in calls {
            if !inject
                && found
                    .iter()
                    .any(|seen| !seen.declared && seen.span.0 <= open && open < seen.span.1)
            {
                continue;
            }
            let argument = &self.raw[open + 1..end.saturating_sub(1).max(open + 1)];
            let (slots, declared) = if inject {
                let slots = LEADING_LITERAL
                    .captures(argument)
                    .map(|capture| vec![capture[2].to_owned()])
                    .unwrap_or_else(|| self.named_slots(&LEADING_NAME, open + 1, end));
                (slots, false)
            } else {
                self.named_registration(open + 1, end).unwrap_or_default()
            };
            found.extend(slots.into_iter().map(|slot| Registration {
                slot,
                injected: inject,
                declared,
                span: (open, end),
            }));
        }
        found.sort_by_key(|registration| registration.span.0);
        found
    }

    fn named_registration(&self, from: usize, end: usize) -> Option<(Vec<String>, bool)> {
        let bytes = self.code.as_bytes();
        let start = (from..end).find(|&at| !bytes[at].is_ascii_whitespace())?;
        if bytes[start] != b'{' {
            return None;
        }
        let object_end = close(bytes, start);
        let depth_one = |at: usize| depth(bytes, start, at) == 1;
        let declared = DECLARATION_FIELD
            .captures_iter(&self.raw[start..object_end])
            .any(|capture| depth_one(start + capture.get(0).expect("match").start()));
        let literal = NAME_FIELD.captures_iter(&self.raw[start..object_end]).find_map(|capture| {
            let at = start + capture.get(0).expect("match").start();
            depth_one(at).then(|| vec![capture[1].to_owned()])
        });
        Some((literal.unwrap_or_else(|| self.named_slots(&NAME_REFERENCE, start, object_end)), declared))
    }

    /// The slots a name stands for: a constant's (`const SLOT = "main";
    /// slots.inject(SLOT, …)`), or all that a helper is called with.
    fn named_slots(&self, pattern: &Regex, from: usize, end: usize) -> Vec<String> {
        let Some(name) = pattern.captures(&self.code[from..end]).and_then(|found| found.get(1)) else {
            return Vec::new();
        };
        let at = from + name.start();
        // `{ name }` inside a helper is the helper's own, whatever else has that name.
        match self.passed_strings(name.as_str(), at) {
            Passed::Strings(slots) => slots,
            Passed::Unread => Vec::new(),
            Passed::NoParameter => self.bound_string(name.as_str(), at).into_iter().collect(),
        }
    }

    /// The strings a parameter `name`, used at `at`, is given by every call of
    /// the helper around it.
    fn passed_strings(&self, name: &str, at: usize) -> Passed {
        let helper = self
            .definitions
            .iter()
            .flat_map(|(helper, spans)| spans.iter().map(move |span| (*helper, *span)))
            .filter(|(_, span)| span.0 <= at && at < span.1)
            .filter_map(|(helper, span)| {
                let open = self.parameters(span)?;
                let is_name = |part: &(usize, usize)| self.code[part.0..part.1].trim() == name;
                Some((helper, span, open, self.arguments(open).iter().position(is_name)?))
            })
            .max_by_key(|(_, span, ..)| span.0);
        let Some((helper, span, open, position)) = helper else {
            return Passed::NoParameter;
        };
        // The name may mean something else by the time it is used.
        let body = close(self.code.as_bytes(), open);
        let word = regex::escape(name);
        let renamed = Regex::new(&format!(
            r"(?:^|[^\w$.])(?:(?:const|let|var|function|class)\s+{word}(?:[^\w$]|$)|{word}\s*(?:=[^=]|[+|&?]{{1,2}}=))|\((?:[^()]*[^\w$.()])?{word}(?:[^\w$()][^()]*)?\)\s*=>|\bfunction[^()]*\((?:[^()]*[^\w$.()])?{word}(?:[^\w$()][^()]*)?\)"
        ))
        .expect("valid pattern");
        if body > at || renamed.is_match(&self.code[body..at]) {
            return Passed::Unread;
        }
        let mut strings = Vec::new();
        for used in IDENT.find_iter(&self.code).filter(|used| used.as_str() == helper) {
            let defines = used.start() < open && span.0 <= used.start();
            let member = self.code[..used.start()].trim_end().ends_with('.');
            if defines || member {
                continue;
            }
            let after = &self.code[used.end()..];
            let call = used.end() + after.len() - after.trim_start().len();
            // Handed on, or defined again: other calls are out of sight.
            if self.code.as_bytes().get(call) != Some(&b'(') {
                return Passed::Unread;
            }
            let Some(text) = self.arguments(call).get(position).and_then(|part| self.whole_string(*part)) else {
                return Passed::Unread;
            };
            if !strings.contains(&text) {
                strings.push(text);
            }
        }
        if strings.is_empty() { Passed::Unread } else { Passed::Strings(strings) }
    }

    /// The bracket that opens the parameters of the function defined in `span`.
    fn parameters(&self, span: (usize, usize)) -> Option<usize> {
        let head = FUNCTION_HEAD.find(&self.code[span.0..span.1])?;
        let open = span.0 + head.end() - 1;
        let after = self.code[close(self.code.as_bytes(), open)..].trim_start();
        (head.as_str().contains("function") || after.starts_with("=>")).then_some(open)
    }

    /// The string an argument is, if it is nothing but one.
    fn whole_string(&self, (from, to): (usize, usize)) -> Option<String> {
        let argument = self.code[from..to].trim();
        if WORD.is_match(argument) {
            return self.bound_string(argument, from);
        }
        let quote = argument.chars().next().filter(|quote| matches!(quote, '\'' | '"' | '`'))?;
        let text = self.string_at(from)?;
        let one = argument.len() >= 2 && argument.ends_with(quote) && argument.matches(quote).count() == 2;
        (one && !text.contains("${")).then_some(text)
    }

    /// The arguments of the call whose bracket opens at `open`.
    pub(super) fn arguments(&self, open: usize) -> Vec<(usize, usize)> {
        let bytes = self.code.as_bytes();
        let end = close(bytes, open).saturating_sub(1).max(open + 1);
        let mut parts = Vec::new();
        let (mut level, mut from) = (0usize, open + 1);
        for (at, byte) in bytes.iter().enumerate().take(end).skip(open + 1) {
            match byte {
                b'(' | b'[' | b'{' => level += 1,
                b')' | b']' | b'}' => level = level.saturating_sub(1),
                b',' if level == 0 => {
                    parts.push((from, at));
                    from = at + 1;
                }
                _ => {}
            }
        }
        parts.push((from, end));
        parts
    }

    /// Calls of the slot service: whether each injects, and its brackets.
    fn registration_calls(&self) -> Vec<(bool, usize, usize)> {
        REGISTRATION
            .captures_iter(&self.code)
            .filter_map(|capture| {
                let whole = capture.get(0).expect("match");
                let call = &self.raw[whole.start()..whole.end()];
                if call.starts_with("get") && !call.contains("slots") {
                    return None;
                }
                let open = whole.end() - 1;
                Some((&capture[1] == "inject", open, close(self.code.as_bytes(), open)))
            })
            .collect()
    }

    /// Whether some registration's slot cannot be named. A helper that passes
    /// its slot on is explained by the registrations it is called with.
    pub(super) fn unread_slot(&self) -> bool {
        let known = self.registrations();
        let inside = |open: usize| known.iter().any(|seen| seen.span.0 <= open && open < seen.span.1);
        self.registration_calls()
            .iter()
            .any(|&(inject, open, _)| !inside(open) && !(inject && known.iter().any(|slot| !slot.injected)))
    }

    /// What `name` is defined as where it is used at `at`.
    pub(super) fn definition(&self, name: &str, at: usize) -> Option<(usize, usize)> {
        let spans = self.definitions.get(name)?;
        spans.iter().rev().find(|span| span.0 <= at).or_else(|| spans.first()).copied()
    }

    /// The string constant `name` is defined as.
    pub(super) fn bound_string(&self, name: &str, at: usize) -> Option<String> {
        let (from, to) = self.definition(name, at)?;
        let value = from + self.code[from..to].find('=')? + 1;
        // Not `name = "a" + b`.
        let text = self.string_at(value)?;
        let rest = self.code[value..to].trim();
        (rest.len() >= 2 && !rest[1..rest.len() - 1].contains(['\'', '"', '`'])).then_some(text)
    }

    /// The `roots` plus every definition they reach.
    pub fn reached(&self, roots: &[(usize, usize)]) -> Vec<(usize, usize)> {
        let mut ranges = roots.to_vec();
        let mut seen: BTreeSet<(usize, usize)> = roots.iter().copied().collect();
        let mut next = 0;
        while next < ranges.len() && ranges.len() < MAX_REACHED {
            let (start, end) = ranges[next];
            next += 1;
            for ident in IDENT.find_iter(&self.code[start..end]) {
                let at = start + ident.start();
                if at > 0 && self.code.as_bytes()[at - 1] == b'.' {
                    continue;
                }
                let Some(spans) = self.definitions.get(&self.raw[at..start + ident.end()]) else {
                    continue;
                };
                let chosen = spans
                    .iter()
                    .rev()
                    .find(|definition| definition.0 <= at)
                    .or_else(|| spans.first())
                    .copied()
                    .expect("non-empty");
                if chosen.0 <= at && at < chosen.1 {
                    continue;
                }
                if seen.insert(chosen) {
                    ranges.push(chosen);
                }
            }
        }
        ranges
    }

    pub fn findings(&self, ranges: &[(usize, usize)]) -> Findings {
        let mut findings = Findings::default();
        for &(start, end) in ranges {
            self.scan(start, end, &mut findings);
        }
        findings
    }

    /// The code outside `ranges` and every definition it reaches: what the
    /// module does to the page besides its slot entries.
    pub fn outside(&self, ranges: &[(usize, usize)]) -> Findings {
        let mut sorted = ranges.to_vec();
        sorted.sort_unstable();
        let mut gaps = Vec::new();
        let mut at = 0;
        for (start, end) in sorted {
            if start > at {
                gaps.push((at, start));
            }
            at = at.max(end);
        }
        if at < self.raw.len() {
            gaps.push((at, self.raw.len()));
        }
        self.findings(&self.reached(&gaps))
    }

    fn scan(&self, start: usize, end: usize, findings: &mut Findings) {
        let code = &self.code[start..end];
        let literal = |open: usize| self.string_at(start + open + 1);
        let mut host_vars: Vec<(String, BTreeSet<ShellRegion>)> = Vec::new();
        for found in HOST_QUERY.captures_iter(code) {
            let open = found.get(0).expect("match").end() - 1;
            let selector = literal(open).map(|value| match &found[1] {
                "getElementById" => format!("#{value}"),
                "getElementsByClassName" => format!(".{value}"),
                _ => value,
            });
            match selector {
                Some(selector) if self.hosted(&selector) => {
                    if !selector.starts_with("style[") && !selector.starts_with('#') {
                        findings.anchors.insert(selector);
                    }
                }
                Some(selector) => {
                    findings.signals.insert(Signal::HostDom);
                    if is_slot_anchor_selector(&selector) {
                        findings.jsc_shims.insert(JscShim::SlotAnchorInjection);
                    }
                    let regions = regions_for_selector(&selector);
                    if !regions.is_empty()
                        && let Some(binding) = HOST_ASSIGNMENT
                            .captures_iter(&code[..found.get(0).expect("match").start()])
                            .last()
                    {
                        host_vars.push((binding[1].to_owned(), regions.clone()));
                    }
                    findings.selectors.insert(selector);
                }
                None => {
                    findings.signals.insert(Signal::HostDom);
                }
            }
        }
        if BODY_MOUNT.is_match(code) {
            findings.signals.insert(Signal::BodyMount);
            findings.jsc_shims.insert(JscShim::SimpleBodyAppend);
        }
        for portal in PORTAL.find_iter(code) {
            let portal_end = close(self.code.as_bytes(), start + portal.end() - 1).min(end);
            if BODY_REFERENCE.is_match(&self.code[start + portal.start()..portal_end]) {
                findings.signals.insert(Signal::BodyMount);
                findings.jsc_shims.insert(JscShim::SimpleBodyAppend);
            }
        }
        for element in ELEMENT.find_iter(code) {
            if let Some(tag) = literal(element.end() - 1) {
                if let Some(signal) = element_signal(&tag) {
                    findings.signals.insert(signal);
                }
            }
        }
        for element in JSX_ELEMENT.captures_iter(code) {
            if let Some(signal) = element_signal(&element[1]) {
                findings.signals.insert(signal);
            }
        }
        for context in CONTEXT.find_iter(code) {
            if let Some(kind) = literal(context.end() - 1) {
                findings
                    .signals
                    .insert(if kind.starts_with("webgl") || kind == "webgpu" {
                        Signal::Webgl
                    } else {
                        Signal::Canvas
                    });
            }
        }
        if WEB_STORAGE.is_match(code) {
            findings.jsc_shims.insert(JscShim::WebStorage);
        }
        if STYLE_CREATION.is_match(code) {
            findings.jsc_shims.insert(JscShim::SelfScopedStyle);
        }
        let mut destructive_regions = BTreeSet::new();
        for destructive in [
            &DESTRUCTIVE_METHOD,
            &DESTRUCTIVE_ASSIGNMENT,
            &HOST_STYLE_WRITE,
        ] {
            for found in destructive.captures_iter(code) {
                if let Some((_, regions)) = host_vars.iter().find(|(name, _)| name == &found[1]) {
                    destructive_regions.extend(regions.iter().copied());
                }
            }
        }
        findings
            .mutated_regions
            .extend(destructive_regions.iter().copied());
        if !destructive_regions.is_empty() && CONTENTEDITABLE_HIJACK.is_match(code) {
            findings.mutated_regions.insert(ShellRegion::Composer);
        }
        for &(from, to) in self.literals.iter().filter(|(from, to)| start <= *from && *to <= end) {
            findings.mutated_regions.extend(stylesheet_mutations(&self.raw[from..to]));
        }
    }

    /// The string literal whose opening quote follows `from` after whitespace.
    pub(super) fn string_at(&self, from: usize) -> Option<String> {
        let rest = &self.raw[from..];
        let skipped = rest.len() - rest.trim_start().len();
        let quote = rest[skipped..].chars().next()?;
        if !matches!(quote, '\'' | '"' | '`') {
            return None;
        }
        let body = &rest[skipped + 1..];
        let mut value = String::new();
        let mut chars = body.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => value.extend(chars.next()),
                c if c == quote => return Some(value),
                '\n' if quote != '`' => return None,
                c => value.push(c),
            }
        }
        None
    }

    /// Whether every alternative of `selector` targets a composer anchor the
    /// native seat provides, the plugin's own stylesheet, or an id it creates.
    fn hosted(&self, selector: &str) -> bool {
        selector.split(',').all(|part| {
            let part = part.trim();
            part.starts_with("style[data-plugin-css")
                || HOSTED_ANCHORS
                    .iter()
                    .any(|anchor| part.contains(&format!("[{anchor}")))
                || part
                    .strip_prefix('#')
                    .map(|rest| {
                        rest.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
                            .next()
                            .unwrap_or("")
                    })
                    .is_some_and(|id| self.own_ids.contains(id))
        })
    }
}

/// Whether `name` is written like a slot of the shell.
pub(super) fn shell_slot(name: &str) -> bool {
    let (area, rest) = name.split_once('.').unwrap_or((name, ""));
    match area {
        "main" | "root" | "rightbar" | "sidebar" => true,
        "conversation" | "settings" | "shell" | "plugins" | "tool" | "contextMenu" | "workspace" | "deliverables"
        | "forge" | "app-cast" | "connectors" | "devtools" | "sidechat" => !rest.is_empty(),
        _ => false,
    }
}

/// Whether `selector` is a simple injection target the JSC shim can map to a native slot.
pub(crate) fn is_slot_anchor_selector(selector: &str) -> bool {
    selector.split(',').all(|part| {
        let part = part.trim();
        part.starts_with("[data-slot=") || part.starts_with("[data-slot\"")
    })
}

/// Shell regions a host selector addresses. Additive overlays such as
/// `[data-shell-overlay]` intentionally do not map to a takeover region.
pub(super) fn regions_for_selector(selector: &str) -> BTreeSet<ShellRegion> {
    let lower = without_class_names(selector).to_ascii_lowercase();
    let mut regions = BTreeSet::new();
    let composer = lower.contains("composer")
        || lower.contains("contenteditable")
        || lower.contains("lexical-editor")
        || lower.contains("textarea");
    if composer {
        regions.insert(ShellRegion::Composer);
    }
    if lower.contains("sidebar.right")
        || lower.contains("sidebar-right")
        || lower.contains("rightbar")
    {
        regions.insert(ShellRegion::Rightbar);
    } else if lower.contains("sidebar") {
        regions.insert(ShellRegion::Sidebar);
    }
    let header = lower.contains("session.header") || lower.contains("data-header") || lower.contains("shell.header");
    if header {
        regions.insert(ShellRegion::Header);
    }
    if !composer && !header && (lower.contains("conversation") || lower.contains("chat")) {
        regions.insert(ShellRegion::Conversation);
    }
    if lower.contains("#root") || lower.contains("#app") || lower.contains("data-dsh-frame") {
        regions.extend([
            ShellRegion::Sidebar,
            ShellRegion::Rightbar,
            ShellRegion::Header,
            ShellRegion::Conversation,
            ShellRegion::Composer,
        ]);
    }
    regions
}

fn token_only_rules(body: &str) -> bool {
    body.split(';')
        .filter(|part| !part.trim().is_empty())
        .all(|part| part.trim_start().starts_with("--"))
}

/// `selector` with its class names removed. A plugin's classes are its own
/// (often hashed CSS-module names such as `.x1_textarea`); the shell's chrome
/// is addressed by element, id and attribute hooks such as `[data-slot=…]`.
fn without_class_names(selector: &str) -> String {
    let mut out = String::with_capacity(selector.len());
    let mut chars = selector.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '.') if chars.peek().is_some_and(|next| next.is_alphabetic() || matches!(next, '_' | '-' | '\\')) => {
                while chars.peek().is_some_and(|next| next.is_alphanumeric() || matches!(next, '_' | '-' | '\\')) {
                    chars.next();
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

/// Whether some alternative of `selector` styles chrome everywhere: a bare
/// `*`, `button`, `input` or `textarea` rule with no class, id or attribute
/// narrowing it to the plugin's own elements.
fn generic_chrome_selector(selector: &str) -> bool {
    selector.split(',').any(|part| {
        let part = part.trim();
        let unscoped = !part.contains(['.', '#', '[']);
        unscoped
            && (part == "*"
                || part.starts_with("button")
                || part.starts_with("input")
                || part.starts_with("textarea"))
    })
}

/// Regions whose built-in chrome a stylesheet mutates. `:root` token rules and
/// selectors that cannot be tied to Oracle chrome stay native/Tier 0 evidence.
pub(crate) fn stylesheet_mutations(css: &str) -> BTreeSet<ShellRegion> {
    let mut regions = BTreeSet::new();
    for block in CSS_BLOCK.captures_iter(css) {
        let selector = block[1].trim();
        let body = block[2].trim();
        if selector.is_empty() || body.len() < 3 || !body.contains(':') {
            continue;
        }
        if selector.starts_with(":root") && token_only_rules(body) {
            continue;
        }
        let mut targeted = regions_for_selector(selector);
        if targeted.is_empty() && generic_chrome_selector(selector) {
            targeted.extend([
                ShellRegion::Sidebar,
                ShellRegion::Rightbar,
                ShellRegion::Header,
                ShellRegion::Conversation,
                ShellRegion::Composer,
            ]);
        }
        regions.extend(targeted);
    }
    regions
}

fn element_signal(tag: &str) -> Option<Signal> {
    match tag {
        "canvas" => Some(Signal::Canvas),
        "iframe" => Some(Signal::Iframe),
        "video" | "audio" => Some(Signal::Media),
        _ => None,
    }
}

/// Whether a `/` after `code` starts a regular expression rather than a division.
fn starts_regex(code: &[u8]) -> bool {
    let end = code.iter().rposition(|byte| !byte.is_ascii_whitespace()).map_or(0, |at| at + 1);
    let Some(&last) = code[..end].last() else {
        return true;
    };
    if last.is_ascii_alphanumeric() || matches!(last, b'_' | b'$') {
        let start = code[..end]
            .iter()
            .rposition(|byte| !(byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')))
            .map_or(0, |at| at + 1);
        return code[..start].last() != Some(&b'.')
            && matches!(
                &code[start..end],
                b"return" | b"typeof" | b"case" | b"in" | b"of" | b"delete" | b"void" | b"throw" | b"new" | b"do"
                    | b"else" | b"instanceof" | b"yield" | b"await"
            );
    }
    !matches!(last, b')' | b']' | b'}' | b'\'' | b'"' | b'`')
}

/// The offset of the `/` that closes the regular expression opened at `open`.
fn regex_end(bytes: &[u8], open: usize) -> Option<usize> {
    let mut class = false;
    let mut at = open + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 1,
            b'\n' => return None,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return Some(at),
            _ => {}
        }
        at += 1;
    }
    None
}

/// `raw` with string, template, regular expression and comment contents (and
/// non-ASCII bytes) replaced by spaces, so byte offsets match the original,
/// and the contents of its strings and templates. The expressions in a
/// template stay; a template is listed whole and the strings in it again.
fn blank(raw: &str) -> (String, Vec<(usize, usize)>) {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = bytes.iter().map(|&byte| if byte.is_ascii() { byte } else { b' ' }).collect();
    let wipe = |from: usize, to: usize, out: &mut Vec<u8>| {
        for byte in &mut out[from..to.min(bytes.len())] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    let mut literals = Vec::new();
    // Templates around the current expression: where each one's contents start
    // and how many braces are open in the expression.
    let mut templates: Vec<(usize, usize)> = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        // Where the text of a template goes on, if this is in one.
        let mut text = None;
        match bytes[at] {
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                let from = at;
                while at < bytes.len() && bytes[at] != b'\n' {
                    at += 1;
                }
                wipe(from, at, &mut out);
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                let from = at;
                at += 2;
                while at + 1 < bytes.len() && !(bytes[at] == b'*' && bytes[at + 1] == b'/') {
                    at += 1;
                }
                at = (at + 2).min(bytes.len());
                wipe(from, at, &mut out);
            }
            b'/' => {
                if starts_regex(&out[..at])
                    && let Some(end) = regex_end(bytes, at)
                {
                    wipe(at + 1, end, &mut out);
                    at = end;
                }
                at += 1;
            }
            quote @ (b'\'' | b'"') => {
                let from = at + 1;
                at += 1;
                while at < bytes.len() && bytes[at] != quote && bytes[at] != b'\n' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at = at.min(bytes.len());
                wipe(from, at, &mut out);
                literals.push((from, at));
                at += 1;
            }
            b'`' => {
                at += 1;
                templates.push((at, 0));
                text = Some(at);
            }
            b'{' => {
                if let Some((_, open)) = templates.last_mut() {
                    *open += 1;
                }
                at += 1;
            }
            b'}' => {
                match templates.last_mut() {
                    Some((_, 0)) => {
                        out[at] = b' ';
                        text = Some(at + 1);
                    }
                    Some((_, open)) => *open -= 1,
                    None => {}
                }
                at += 1;
            }
            _ => at += 1,
        }
        let Some(from) = text else { continue };
        while at < bytes.len() && bytes[at] != b'`' && !bytes[at..].starts_with(b"${") {
            at += if bytes[at] == b'\\' { 2 } else { 1 };
        }
        at = at.min(bytes.len());
        if bytes[at..].starts_with(b"${") {
            at += 2;
            wipe(from, at, &mut out);
            continue;
        }
        wipe(from, at, &mut out);
        let (start, _) = templates.pop().expect("in a template");
        literals.push((start, at));
        at += 1;
    }
    (String::from_utf8(out).expect("ASCII"), literals)
}

/// Offset just past the bracket matching the one at `open`.
pub(super) fn close(code: &[u8], open: usize) -> usize {
    let mut level = 0usize;
    for (at, &byte) in code.iter().enumerate().skip(open) {
        match byte {
            b'(' | b'[' | b'{' => level += 1,
            b')' | b']' | b'}' => {
                level = level.saturating_sub(1);
                if level == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    code.len()
}

fn next_brace(code: &[u8], from: usize) -> Option<usize> {
    let at = (from..code.len()).find(|&at| !code[at].is_ascii_whitespace())?;
    (code[at] == b'{').then_some(at)
}

/// Bracket depth at `at`, counted from `from`.
pub(super) fn depth(code: &[u8], from: usize, at: usize) -> usize {
    code[from..at]
        .iter()
        .fold(0usize, |level, &byte| match byte {
            b'(' | b'[' | b'{' => level + 1,
            b')' | b']' | b'}' => level.saturating_sub(1),
            _ => level,
        })
}

/// End of the binding initializer starting at `from`.
fn expression_end(code: &[u8], from: usize) -> usize {
    let mut at = from;
    while at < code.len() {
        match code[at] {
            b'(' | b'[' | b'{' => at = close(code, at),
            b')' | b']' | b'}' | b';' | b',' => return at,
            b'\n' if starts_statement(&code[at..]) => return at,
            _ => at += 1,
        }
    }
    code.len()
}

fn starts_statement(rest: &[u8]) -> bool {
    let text = std::str::from_utf8(rest).unwrap_or("").trim_start();
    [
        "const ", "let ", "var ", "function", "export ", "import ", "class ", "return ",
    ]
    .iter()
    .any(|keyword| text.starts_with(keyword))
}

