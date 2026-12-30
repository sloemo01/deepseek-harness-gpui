//! Where things stand in a hand-written YAML file, so that single keys can be
//! changed without writing the rest anew. It reads the block style and flow
//! collections on one line. For anything else it answers `None`, and the file
//! stays as it is.

/// A value and the place it takes. Columns are byte positions in a line.
pub(super) struct Node {
    pub kind: Kind,
    /// Where the value starts, and where it ends when it is on one line.
    pub line: usize,
    pub col: usize,
    pub end: usize,
    /// The last line that belongs to it.
    pub last: usize,
    pub flow: bool,
}

pub(super) enum Kind {
    Map(Vec<Pair>),
    Seq(Vec<Node>),
    /// Nothing after the key or the dash.
    Empty,
    Scalar,
    /// A text or collection over several lines.
    Long,
}

pub(super) struct Pair {
    pub key: String,
    pub line: usize,
    pub col: usize,
    pub key_end: usize,
    pub value: Node,
}

impl Node {
    pub fn get(&self, key: &str) -> Option<&Pair> {
        match &self.kind {
            Kind::Map(pairs) => pairs.iter().rev().find(|pair| pair.key == key),
            _ => None,
        }
    }
}

/// The start of the comment in a line without its line break.
pub(super) fn comment_at(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' | b'\'' if starts_value(&line[..at]) => match quote_end(line, at) {
                Some(end) => {
                    at = end;
                    continue;
                }
                None => return None,
            },
            b'#' if at == 0 || bytes[at - 1] == b' ' || bytes[at - 1] == b'\t' => return Some(at),
            _ => {}
        }
        at += 1;
    }
    None
}

/// Whether a quote after `before` opens a quoted text.
fn starts_value(before: &str) -> bool {
    let before = before.trim_end();
    before.is_empty() || before.ends_with([':', '-', '[', '{', ',']) || before.ends_with("!!js")
}

/// The position after the quote that closes the one at `at`.
fn quote_end(line: &str, at: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let quote = bytes[at];
    let mut next = at + 1;
    while next < bytes.len() {
        if quote == b'"' && bytes[next] == b'\\' {
            next += 2;
        } else if bytes[next] != quote {
            next += 1;
        } else if quote == b'\'' && bytes.get(next + 1) == Some(&b'\'') {
            next += 2;
        } else {
            return Some(next + 1);
        }
    }
    None
}

struct Reader<'a> {
    lines: &'a [&'a str],
}

impl<'a> Reader<'a> {
    fn code(&self, line: usize) -> &'a str {
        let text = self.lines[line];
        text[..comment_at(text).unwrap_or(text.len())].trim_end()
    }

    fn indent(&self, line: usize) -> usize {
        self.lines[line].len() - self.lines[line].trim_start_matches(' ').len()
    }

    /// The first line from `from` that holds something.
    fn next(&self, from: usize) -> Option<usize> {
        (from..self.lines.len()).find(|&line| {
            let code = self.code(line).trim_start();
            !code.is_empty() && code != "---"
        })
    }

    fn is_item(&self, line: usize, col: usize) -> bool {
        let rest = &self.code(line)[col..];
        rest == "-" || rest.starts_with("- ")
    }

    fn block(&self, line: usize, col: usize) -> Option<Node> {
        let seq = self.is_item(line, col);
        let (mut items, mut pairs) = (Vec::new(), Vec::new());
        let mut at = Some(line);
        let mut last = line;
        while let Some(current) = at {
            if current != line {
                let indent = self.indent(current);
                if indent > col {
                    return None;
                }
                if indent < col || self.is_item(current, col) != seq {
                    break;
                }
            }
            if seq {
                let item = self.item(current, col)?;
                last = item.last;
                items.push(item);
            } else {
                let pair = self.pair(current, col)?;
                last = pair.value.last;
                pairs.push(pair);
            }
            at = self.next(last + 1);
        }
        let kind = if seq {
            Kind::Seq(items)
        } else {
            Kind::Map(pairs)
        };
        Some(Node {
            kind,
            line,
            col,
            end: col,
            last,
            flow: false,
        })
    }

    fn item(&self, line: usize, col: usize) -> Option<Node> {
        let code = self.code(line);
        let rest = &code[col + 1..];
        let start = col + 1 + (rest.len() - rest.trim_start().len());
        let rest = &code[start.min(code.len())..];
        if rest.starts_with("- ") {
            return None;
        }
        if !rest.is_empty()
            && !rest.starts_with(['{', '[', '!', '&', '*', '|', '>'])
            && key_at(code, start).is_some()
        {
            // A mapping that starts beside its dash.
            let mut pairs = vec![self.pair(line, start)?];
            let mut last = pairs[0].value.last;
            while let Some(next) = self.next(last + 1) {
                let indent = self.indent(next);
                if indent < start {
                    break;
                }
                if indent > start {
                    return None;
                }
                let pair = self.pair(next, start)?;
                last = pair.value.last;
                pairs.push(pair);
            }
            return Some(Node {
                kind: Kind::Map(pairs),
                line,
                col: start,
                end: start,
                last,
                flow: false,
            });
        }
        self.value(line, start.min(code.len()), col, false)
    }

    fn pair(&self, line: usize, col: usize) -> Option<Pair> {
        let (key, key_end, after) = key_at(self.code(line), col)?;
        let value = self.value(line, after, col, true)?;
        Some(Pair {
            key,
            line,
            col,
            key_end,
            value,
        })
    }

    /// The value from `from` on `line`, below a key or dash at column `parent`.
    fn value(&self, line: usize, from: usize, parent: usize, under_key: bool) -> Option<Node> {
        let code = self.code(line);
        let rest = &code[from..];
        let col = from + (rest.len() - rest.trim_start().len());
        let rest = &code[col..];
        let node = |kind, end, last| {
            Some(Node {
                kind,
                line,
                col,
                end,
                last,
                flow: false,
            })
        };
        // Tags and anchors stand before the value they belong to.
        let mut bare = rest;
        while bare.starts_with(['!', '&']) {
            bare = bare
                .split_once(' ')
                .map_or("", |(_, after)| after.trim_start());
        }
        if bare.is_empty() && !rest.starts_with("!!") {
            if let Some(next) = self.next(line + 1) {
                let indent = self.indent(next);
                // A list may stand at the column of its key.
                if indent > parent || (under_key && indent == parent && self.is_item(next, indent))
                {
                    return self.block(next, indent);
                }
            }
            return node(Kind::Empty, col, line);
        }
        let start = code.len() - bare.len();
        if bare.starts_with(['{', '[']) {
            if let Some((mut found, end)) = flow(code, line, start) {
                if !code[end..].trim().is_empty() {
                    return None;
                }
                found.col = col;
                return Some(found);
            }
            let last = self.closing_line(line, start)?;
            return node(Kind::Long, col, last);
        }
        if bare.starts_with(['|', '>']) {
            let mut last = line;
            for next in line + 1..self.lines.len() {
                if self.lines[next].trim().is_empty() {
                    continue;
                }
                if self.indent(next) <= parent {
                    break;
                }
                last = next;
            }
            return node(Kind::Long, col, last);
        }
        if bare.starts_with(['"', '\'']) {
            let text = self.lines[line];
            return match quote_end(text, start) {
                Some(end) => node(Kind::Scalar, end, line),
                None => {
                    let quote = bare.chars().next()?;
                    let last = (line + 1..self.lines.len())
                        .find(|&next| self.lines[next].contains(quote))?;
                    node(Kind::Long, col, last)
                }
            };
        }
        let mut last = line;
        while let Some(next) = self
            .next(last + 1)
            .filter(|&next| self.indent(next) > parent)
        {
            last = next;
        }
        node(
            if last == line {
                Kind::Scalar
            } else {
                Kind::Long
            },
            code.len(),
            last,
        )
    }

    /// The line on which the collection opened at `col` of `line` closes.
    fn closing_line(&self, line: usize, col: usize) -> Option<usize> {
        let mut depth = 0usize;
        let mut from = col;
        for current in line..self.lines.len() {
            let code = self.code(current);
            let mut at = from;
            while at < code.len() {
                match code.as_bytes()[at] {
                    b'"' | b'\'' if starts_value(&code[..at]) => {
                        at = quote_end(code, at)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            return Some(current);
                        }
                    }
                    _ => {}
                }
                at += 1;
            }
            from = 0;
        }
        None
    }
}

/// The key that starts at `col`: its name, where it ends and where its value may start.
fn key_at(code: &str, col: usize) -> Option<(String, usize, usize)> {
    let rest = &code[col..];
    let colon = |from: usize| {
        let after = code[from..].trim_start();
        (after == ":" || after.starts_with(": ")).then(|| code.len() - after.len())
    };
    if rest.starts_with(['"', '\'']) {
        let end = quote_end(code, col)?;
        let at = colon(end)?;
        return Some((code[col + 1..end - 1].to_owned(), end, at + 1));
    }
    let at = rest
        .match_indices(':')
        .find(|(at, _)| rest[at + 1..].is_empty() || rest[at + 1..].starts_with(' '))?
        .0;
    let name = rest[..at].trim_end();
    Some((name.to_owned(), col + name.len(), col + at + 1))
}

/// A collection that opens and closes on one line, and the column after it.
fn flow(code: &str, line: usize, col: usize) -> Option<(Node, usize)> {
    let map = code.as_bytes()[col] == b'{';
    let close = if map { b'}' } else { b']' };
    let skip = |at: usize| at + (code[at..].len() - code[at..].trim_start().len());
    let (mut items, mut pairs) = (Vec::new(), Vec::new());
    let mut at = skip(col + 1);
    loop {
        if *code.as_bytes().get(at)? == close {
            break;
        }
        let key = if map {
            let (name, end, after) = if code[at..].starts_with(['"', '\'']) {
                let end = quote_end(code, at)?;
                let colon = skip(end);
                (
                    code[at + 1..end - 1].to_owned(),
                    end,
                    code[colon..].starts_with(':').then_some(colon + 1)?,
                )
            } else {
                let colon = at + code[at..].find([':', ',', '{', '}'])?;
                if code.as_bytes()[colon] != b':' {
                    return None;
                }
                let name = code[at..colon].trim_end();
                (name.to_owned(), at + name.len(), colon + 1)
            };
            let key = (name, at, end);
            at = skip(after);
            Some(key)
        } else {
            None
        };
        let value = if code[at..].starts_with(['{', '[']) {
            let (node, end) = flow(code, line, at)?;
            at = end;
            node
        } else {
            let start = at;
            let mut bare = &code[at..];
            while bare.starts_with('!') {
                bare = bare
                    .split_once(' ')
                    .map_or("", |(_, after)| after.trim_start());
            }
            let text = code.len() - bare.len();
            let end = if bare.starts_with(['"', '\'']) {
                quote_end(code, text)?
            } else {
                let stop = text + code[text..].find([',', '}', ']'])?;
                start + code[start..stop].trim_end().len()
            };
            at = end;
            let kind = if start == end {
                Kind::Empty
            } else {
                Kind::Scalar
            };
            Node {
                kind,
                line,
                col: start,
                end,
                last: line,
                flow: true,
            }
        };
        match key {
            Some((key, col, key_end)) => pairs.push(Pair {
                key,
                line,
                col,
                key_end,
                value,
            }),
            None => items.push(value),
        }
        at = skip(at);
        match code.as_bytes().get(at)? {
            b',' => at = skip(at + 1),
            byte if *byte == close => break,
            _ => return None,
        }
    }
    let kind = if map {
        Kind::Map(pairs)
    } else {
        Kind::Seq(items)
    };
    Some((
        Node {
            kind,
            line,
            col,
            end: at + 1,
            last: line,
            flow: true,
        },
        at + 1,
    ))
}

/// The top value of a file, from its lines without their line breaks.
pub(super) fn read(lines: &[&str]) -> Option<Node> {
    if lines
        .iter()
        .any(|line| line.trim_start_matches(' ').starts_with('\t'))
    {
        return None;
    }
    let reader = Reader { lines };
    let first = reader.next(0)?;
    // A list in brackets has no lines to edit.
    if reader.code(first).trim_start().starts_with(['[', '{']) {
        return None;
    }
    let root = reader.block(first, reader.indent(first))?;
    reader.next(root.last + 1).is_none().then_some(root)
}
