use std::collections::VecDeque;
use std::num::NonZeroUsize;

const COALESCED_CHUNK_UNITS: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
pub struct ScrollbackPage {
    pub text: String,
    pub total_lines: usize,
    pub line_begin: usize,
    pub line_end: usize,
    pub truncated: bool,
}

struct TextChunk {
    text: String,
    /// UTF-8 byte offset of the first retained scalar; always on a char boundary.
    start: usize,
}

/// Amortized owner of the retained suffix.
///
/// The byte and line caps bound retained content. Chunks are compacted only after at least
/// half of their head has been evicted, so small producer writes do not copy the complete
/// scrollback on every append and oversized inputs are sliced before taking ownership.
struct RetainedText {
    chunks: VecDeque<TextChunk>,
    bytes: usize,
    newlines: usize,
    max_bytes: usize,
    max_lines: usize,
}

impl RetainedText {
    fn new(max_bytes: usize, max_lines: usize) -> Self {
        Self {
            chunks: VecDeque::new(),
            bytes: 0,
            newlines: 0,
            max_bytes,
            max_lines,
        }
    }

    /// Append text, returning whether any input or previously retained text was dropped.
    fn append(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        let chunk_start = utf8_tail_start(text, self.max_bytes);
        let text = &text[chunk_start..];
        let mut dropped = chunk_start != 0;
        if text.is_empty() {
            // The newest scalar is larger than the complete byte cap. A contiguous suffix
            // cannot skip it, so even previously retained text is unreachable.
            self.chunks.clear();
            self.bytes = 0;
            self.newlines = 0;
            return dropped;
        }
        self.bytes += text.len();
        self.newlines += text.bytes().filter(|byte| *byte == b'\n').count();
        let coalesce = self.chunks.len() > 1
            && self
                .chunks
                .back()
                .is_some_and(|tail| tail.text.len() + text.len() <= COALESCED_CHUNK_UNITS);
        if coalesce {
            self.chunks
                .back_mut()
                .expect("coalescing requires a tail")
                .text
                .push_str(text);
        } else {
            self.chunks.push_back(TextChunk {
                text: text.to_owned(),
                start: 0,
            });
        }

        while self.bytes > self.max_bytes || self.newlines >= self.max_lines {
            let Some(front) = self.chunks.front_mut() else {
                break;
            };
            let first = front.text[front.start..]
                .chars()
                .next()
                .expect("nonempty chunks always retain a scalar");
            if first == '\n' {
                self.newlines = self.newlines.saturating_sub(1);
            }
            self.bytes = self.bytes.saturating_sub(first.len_utf8());
            front.start += first.len_utf8();
            dropped = true;
            if front.start == front.text.len() {
                self.chunks.pop_front();
            }
        }
        if let Some(front) = self.chunks.front_mut() {
            if front.start >= front.text.len() / 2 {
                front.text = front.text[front.start..].to_owned();
                front.start = 0;
            }
        }
        dropped
    }

    fn snapshot(&self) -> String {
        let mut text = String::with_capacity(self.bytes);
        for chunk in &self.chunks {
            text.push_str(&chunk.text[chunk.start..]);
        }
        text
    }
}

/// Bounded scrollback for already-decoded, sanitized terminal output.
///
/// Retention is bounded by both UTF-8 bytes and logical lines. Reads assemble a transient page
/// from that retained suffix; they do not extend the lifetime of producer input or unbounded output.
pub struct Scrollback {
    retained: RetainedText,
    max_read_bytes: usize,
    truncated: bool,
}

impl Scrollback {
    pub fn new(max_bytes: usize, max_lines: NonZeroUsize, max_read_bytes: usize) -> Self {
        Self {
            retained: RetainedText::new(max_bytes, max_lines.get()),
            max_read_bytes,
            truncated: false,
        }
    }

    pub fn push(&mut self, chunk: &str) {
        self.truncated |= self.retained.append(chunk);
    }

    pub fn read(&self, offset: usize, count: NonZeroUsize) -> ScrollbackPage {
        let text = self.retained.snapshot();
        let total_lines = line_count(&text);
        let mut page = ScrollbackPage {
            text: String::new(),
            total_lines,
            line_begin: offset,
            line_end: offset,
            truncated: self.truncated,
        };
        if offset >= total_lines {
            return page;
        }
        let end = if offset == 0 {
            text.len()
        } else {
            text.rmatch_indices('\n')
                .nth(offset - 1)
                .map(|(index, _)| index)
                .unwrap()
        };
        let before_end = &text[..end];
        let start = before_end
            .rmatch_indices('\n')
            .nth(count.get() - 1)
            .map_or(0, |(index, _)| index + 1);
        let requested = &before_end[start..];
        let clipped = utf8_tail_start(requested, self.max_read_bytes);
        page.text = requested[clipped..].to_owned();
        page.line_end += line_count(&page.text);
        page.truncated |= clipped != 0;
        page
    }
}

fn line_count(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.bytes().filter(|byte| *byte == b'\n').count() + 1
    }
}

fn utf8_tail_start(text: &str, max_bytes: usize) -> usize {
    let mut start = text.len().saturating_sub(max_bytes);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    start
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_from_newest_and_preserves_utf8_when_evicting() {
        let count = NonZeroUsize::new(3).unwrap();
        let mut scrollback = Scrollback::new(20, count, 6);
        scrollback.push("old\nfirst\n");
        scrollback.push("🦀🦀\nlast");
        assert_eq!(
            scrollback.read(1, count),
            ScrollbackPage {
                text: "🦀".into(),
                total_lines: 3,
                line_begin: 1,
                line_end: 2,
                truncated: true,
            }
        );
        assert_eq!(scrollback.read(0, NonZeroUsize::MIN).text, "last");
        assert_eq!(scrollback.read(2, NonZeroUsize::MIN).text, "first");
        assert_eq!(scrollback.read(3, count).line_end, 3);
        scrollback.push("🦀".repeat(30).as_str());
        assert_eq!(scrollback.read(0, count).text, "🦀");
    }

    fn reference_tail(text: &str, max_bytes: usize) -> (String, bool) {
        if text.len() <= max_bytes {
            return (text.to_owned(), false);
        }
        let start = utf8_tail_start(text, max_bytes);
        (text[start..].to_owned(), true)
    }

    fn reference_push(
        retained: &mut String,
        truncated: &mut bool,
        chunk: &str,
        max_bytes: usize,
        max_lines: usize,
    ) {
        retained.push_str(chunk);
        let lines: Vec<&str> = retained.split('\n').collect();
        if lines.len() > max_lines {
            *retained = lines[lines.len() - max_lines..].join("\n");
            *truncated = true;
        }
        let (text, byte_truncated) = reference_tail(retained, max_bytes);
        *retained = text;
        *truncated |= byte_truncated;
    }

    #[test]
    fn tiny_chunks_match_eager_reference_through_retention_rollovers() {
        for (max_bytes, max_lines, max_read) in [(1, 1, 1), (17, 3, 7), (4099, 5, 64)] {
            let lines = NonZeroUsize::new(max_lines).unwrap();
            let mut scrollback = Scrollback::new(max_bytes, lines, max_read);
            let mut retained = String::new();
            let mut truncated = false;
            let alphabet = [
                "a",
                "bc",
                "\n",
                "\n\n",
                "界",
                "😀",
                "éz",
                "long line\nend\n",
            ];
            let mut state = 0x12345678u32;
            for index in 0..180 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let chunk = alphabet[(state as usize) % alphabet.len()];
                scrollback.push(chunk);
                reference_push(&mut retained, &mut truncated, chunk, max_bytes, max_lines);
                assert_eq!(
                    scrollback.retained.snapshot(),
                    retained,
                    "chunk {index} with bounds {max_bytes}/{max_lines}"
                );
                if index % 17 == 0 {
                    assert!(scrollback.read(0, lines).total_lines <= max_lines);
                }
            }
        }
    }

    #[test]
    fn trailing_empty_lines_count_against_the_logical_line_bound() {
        let count = NonZeroUsize::new(3).unwrap();
        let mut scrollback = Scrollback::new(64, count, 64);
        scrollback.push("a\nb\n");
        assert_eq!(scrollback.read(0, count).text, "a\nb\n");
        scrollback.push("\n");
        let page = scrollback.read(0, count);
        assert_eq!(page.text, "b\n\n");
        assert!(page.truncated);
    }
}
