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
const HOSTED_ANCHORS: [&str; 4] = [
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

pattern!(REGISTRATION, r"\bslots\s*\.\s*(inject|register)\s*\(");
pattern!(LEADING_LITERAL, r#"^\s*(['"`])([A-Za-z0-9_.:\-]+)['"`]"#);
pattern!(NAME_FIELD, r#"\bname\s*:\s*['"`]([A-Za-z0-9_.:\-]+)['"`]"#);
pattern!(DECLARATION_FIELD, r"\b(?:children|kind|scope)\s*:");
pattern!(FUNCTION, r"\bfunction\s*\*?\s*([A-Za-z_$][\w$]*)\s*\(");
pattern!(BINDING, r"\b(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=");
pattern!(CLASS, r"\bclass\s+([A-Za-z_$][\w$]*)[^{;]*\{");
pattern!(IDENT, r"[A-Za-z_$][\w$]*");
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
    pub declared: bool,
    pub span: (usize, usize),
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
    raw: &'a str,
    code: String,
    definitions: HashMap<&'a str, Vec<(usize, usize)>>,
    own_ids: BTreeSet<String>,
}

impl<'a> Source<'a> {
    pub fn new(raw: &'a str) -> Self {
        let code = blank(raw);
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
            definitions,
            own_ids,
        }
    }

    /// Slot injections and named slot declarations. A registration nested in
    /// an injection is that injection's entry, not a slot of its own.
    pub fn registrations(&self) -> Vec<Registration> {
        let bytes = self.code.as_bytes();
        let mut found: Vec<Registration> = Vec::new();
        let mut calls: Vec<(bool, usize, usize)> = REGISTRATION
            .captures_iter(&self.code)
            .map(|capture| {
                let whole = capture.get(0).expect("match");
                let open = whole.end() - 1;
                (&capture[1] == "inject", open, close(bytes, open))
            })
            .collect();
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
            let registration = if inject {
                LEADING_LITERAL
                    .captures(argument)
                    .map(|capture| (capture[2].to_owned(), false))
            } else {
                self.named_registration(open + 1, end)
            };
            if let Some((slot, declared)) = registration {
                found.push(Registration {
                    slot,
                    declared,
                    span: (open, end),
                });
            }
        }
        found.sort_by_key(|registration| registration.span.0);
        found
    }

    fn named_registration(&self, from: usize, end: usize) -> Option<(String, bool)> {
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
        NAME_FIELD
            .captures_iter(&self.raw[start..object_end])
            .find_map(|capture| {
                let at = start + capture.get(0).expect("match").start();
                depth_one(at).then(|| (capture[1].to_owned(), declared))
            })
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
        for css in string_literals(&self.raw[start..end]) {
            findings.mutated_regions.extend(stylesheet_mutations(css));
        }
    }

    /// The string literal whose opening quote follows `from` after whitespace.
    fn string_at(&self, from: usize) -> Option<String> {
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

/// Whether `selector` is a simple injection target the JSC shim can map to a native slot.
pub(crate) fn is_slot_anchor_selector(selector: &str) -> bool {
    selector.split(',').all(|part| {
        let part = part.trim();
        part.starts_with("[data-slot=") || part.starts_with("[data-slot\"")
    })
}

/// Shell regions a host selector addresses. Additive overlays such as
/// `[data-shell-overlay]` intentionally do not map to a takeover region.
fn regions_for_selector(selector: &str) -> BTreeSet<ShellRegion> {
    let lower = selector.to_ascii_lowercase();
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

fn generic_chrome_selector(selector: &str) -> bool {
    let selector = selector.trim_start();
    selector == "*"
        || selector.starts_with("button")
        || selector.starts_with("input")
        || selector.starts_with("textarea")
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

/// String and template literal contents in `raw`. This deliberately ignores
/// escape semantics beyond quote skipping; it is only a lexical evidence scan.
fn string_literals(raw: &str) -> Vec<&str> {
    let bytes = raw.as_bytes();
    let mut literals = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let quote = bytes[at];
        if !matches!(quote, b'\'' | b'"' | b'`') {
            at += 1;
            continue;
        }
        let start = at + 1;
        at += 1;
        while at < bytes.len() {
            if bytes[at] == b'\\' {
                at += 2;
                continue;
            }
            if bytes[at] == quote {
                break;
            }
            if quote != b'`' && bytes[at] == b'\n' {
                break;
            }
            at += 1;
        }
        if at <= bytes.len() && at >= start {
            literals.push(&raw[start..at.min(raw.len())]);
        }
        at += 1;
    }
    literals
}

fn element_signal(tag: &str) -> Option<Signal> {
    match tag {
        "canvas" => Some(Signal::Canvas),
        "iframe" => Some(Signal::Iframe),
        "video" | "audio" => Some(Signal::Media),
        _ => None,
    }
}

/// `raw` with string, template and comment contents (and non-ASCII bytes)
/// replaced by spaces, so byte offsets match the original.
fn blank(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = bytes
        .iter()
        .map(|&b| if b.is_ascii() { b } else { b' ' })
        .collect();
    let wipe = |from: usize, to: usize, out: &mut Vec<u8>| {
        for byte in &mut out[from..to.min(bytes.len())] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    let mut at = 0;
    while at < bytes.len() {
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
            quote @ (b'\'' | b'"' | b'`') => {
                let from = at + 1;
                at += 1;
                while at < bytes.len() && bytes[at] != quote {
                    if bytes[at] == b'\\' {
                        at += 1;
                    } else if quote != b'`' && bytes[at] == b'\n' {
                        break;
                    }
                    at += 1;
                }
                wipe(from, at, &mut out);
                at += 1;
            }
            _ => at += 1,
        }
    }
    String::from_utf8(out).expect("ASCII")
}

/// Offset just past the bracket matching the one at `open`.
fn close(code: &[u8], open: usize) -> usize {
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
fn depth(code: &[u8], from: usize, at: usize) -> usize {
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
