//! Dist-file serving behavior and the authenticated index resource.
//!
//! The functions in this module intentionally mirror the oracle's operation
//! order: method rejection happens before the resource runs; the request abort
//! signal is checked before path resolution; filesystem reads are live reads;
//! all GET work (including rendering) runs for HEAD before the body is
//! discarded; and non-index assets revalidate through a weak SHA-1 ETag.

use std::io;

use dsh_prelude::tokio::fs;
use dsh_prelude::tokio::io::AsyncReadExt;
use sha1::{Digest, Sha1};
use url::Url;

use super::model::{
    AbortSignal, AuthRequirement, Config, HTML_MIME, IndexRenderer, Method, PeerScope, ServeError,
    StaticFileBody, StaticRequest, StaticResponse,
};
use super::path;

/// Cordis `apply` reduced to its implementable cross-lane seam: construct the
/// fallback resource and claim the webserver seat. The returned disposer is the
/// seat owner's exact effect-disposal handle; invoking it releases the seat.
/// Connection admission remains centralized in the webserver implementation,
/// as in the TypeScript composition.
pub fn apply(
    registry: &mut impl super::model::FallbackSeatRegistry,
    config: Config,
) -> Result<Box<dyn FnOnce() + Send>, String> {
    registry.register_fallback(FallbackResource::new(config))
}

const MIME: [(&str, &str); 20] = [
    (".html", HTML_MIME),
    (".js", "text/javascript; charset=utf-8"),
    (".mjs", "text/javascript; charset=utf-8"),
    (".css", "text/css; charset=utf-8"),
    (".wasm", "application/wasm"),
    (".woff", "font/woff"),
    (".woff2", "font/woff2"),
    (".ttf", "font/ttf"),
    (".otf", "font/otf"),
    (".ico", "image/x-icon"),
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".gif", "image/gif"),
    (".webp", "image/webp"),
    // Launchers require an image Content-Type for the install icons.
    (".png", "image/png"),
    (".svg", "image/svg+xml"),
    (".json", "application/json"),
    (".map", "application/json"),
    (".webmanifest", "application/manifest+json"),
    // The packed VFS image is its own bytes, never a Content-Encoding.
    (".gz", "application/gzip"),
];

/// MIME lookup for the exact oracle extension table.
pub fn mime_for_extension(extension: &str) -> &'static str {
    MIME.iter()
        .find_map(|(candidate, mime)| (*candidate == extension).then_some(*mime))
        .unwrap_or("application/octet-stream")
}

/// A cloneable fallback resource suitable for registration in the webserver's
/// single-owner fallback seat. Cloning the resource shares no mutable state;
/// every request re-reads the dist files, so a rebuild is visible immediately.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FallbackResource {
    dist_index: String,
    dist_root: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IndexDocument {
    Shell,
    PluginRuntime,
}

impl FallbackResource {
    /// Build the resource from the plugin config. `dist_root` is the lexical
    /// `dirname(distIndex)`, not a canonicalized path, matching the oracle's
    /// traversal fence byte-for-byte.
    pub fn new(config: Config) -> Self {
        let dist_root = path::dirname(&config.dist_index);
        Self {
            dist_index: config.dist_index,
            dist_root,
        }
    }

    pub fn dist_index(&self) -> &str {
        &self.dist_index
    }

    pub fn dist_root(&self) -> &str {
        &self.dist_root
    }

    /// Decode and resolve a request pathname into the same lexical target the
    /// TypeScript implementation derives with
    /// `resolve(normalize(join(distRoot, decodeURIComponent(pathname))))`.
    pub fn target_for_url(&self, url: &Url) -> Result<String, ServeError> {
        let pathname = match url.path() {
            "/gpui/" => "/gpui/index.html",
            pathname => pathname,
        };
        let decoded = strict_decode_uri_component(pathname)?;
        Ok(path::resolve_join(&self.dist_root, &decoded))
    }

    fn inside_dist_root(&self, target: &str) -> bool {
        if target == self.dist_root {
            return true;
        }
        let separator = if path::windows() { '\\' } else { '/' };
        let mut prefix = self.dist_root.clone();
        prefix.push(separator);
        target.starts_with(&prefix)
    }

    fn index_document(&self, target: &str) -> Option<IndexDocument> {
        if target == self.dist_root || target == self.dist_index {
            return Some(IndexDocument::Shell);
        }
        let plugin_runtime = path::resolve_join(&self.dist_root, "/gpui/plugin-runtime.html");
        (target == plugin_runtime).then_some(IndexDocument::PluginRuntime)
    }

    /// The synchronous fallback-seat auth selector. Rendered application
    /// documents require browser authentication because index injection rows can
    /// carry plugin configuration and executable markup; every other target
    /// (including misses and traversal attempts) is anonymous. Malformed escapes
    /// reject before classification, as `decodeURIComponent` does in the oracle.
    pub fn authorization(&self, url: &Url) -> Result<AuthRequirement, ServeError> {
        let target = self.target_for_url(url)?;
        if self.index_document(&target).is_some() {
            Ok(AuthRequirement::Required)
        } else {
            Ok(AuthRequirement::Anonymous)
        }
    }

    /// Answer one fallback request. The webserver centrally performs HTTP
    /// admission before calling this method; trusted in-process readers pass
    /// their explicit peer without browser authentication. This method itself
    /// therefore implements only resource semantics, not Connection admission.
    pub async fn serve<P, R>(
        &self,
        request: &StaticRequest,
        peer: &P,
        renderer: &R,
        signal: &dyn AbortSignal,
    ) -> Result<StaticResponse, ServeError>
    where
        P: PeerScope + ?Sized,
        R: IndexRenderer<P> + ?Sized,
    {
        // The webserver answers unsupported methods before a resource runs.
        if !request.method.is_get_or_head() {
            return Ok(StaticResponse {
                status: 405,
                headers: vec![("allow".to_owned(), "GET, HEAD".to_owned())],
                body: Vec::new(),
                body_file: None,
            });
        }
        throw_if_request_aborted(signal)?;

        let target = self.target_for_url(&request.url)?;
        // Traversal rejection: the target must be distRoot itself (`/`) or stay
        // under it. The separator is platform-owned because Node resolve emits
        // backslash paths on Windows.
        if !self.inside_dist_root(&target) {
            return Ok(StaticResponse::empty(403));
        }

        let Some(document) = self.index_document(&target) else {
            return self.serve_file(request, &target).await;
        };

        self.serve_index(request, &target, document, peer, renderer, signal)
            .await
    }

    async fn serve_file(
        &self,
        request: &StaticRequest,
        target: &str,
    ) -> Result<StaticResponse, ServeError> {
        let file = match read_file_bounded(target).await {
            Ok(file) => file,
            Err(error) if is_static_miss(&error) => return Ok(StaticResponse::empty(404)),
            Err(error) => return Err(ServeError::Io(error)),
        };

        // Weak because gzip can change the transferred bytes. The digest uses
        // the exact file bytes and base64url without padding.
        let etag = format!("W/\"{}\"", file.etag);
        let cache_control = if is_hash_addressed(target) {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        let cache = vec![
            ("cache-control".to_owned(), cache_control.to_owned()),
            ("etag".to_owned(), etag.clone()),
        ];
        if request.header("if-none-match").as_deref() == Some(etag.as_str()) {
            return Ok(StaticResponse {
                status: 304,
                headers: cache,
                body: Vec::new(),
                body_file: None,
            });
        }

        let mut headers = vec![(
            "content-type".to_owned(),
            mime_for_extension(path::extname(target)).to_owned(),
        )];
        headers.extend(cache);
        if request.method == Method::Head {
            return Ok(StaticResponse {
                status: 200,
                headers,
                body: Vec::new(),
                body_file: None,
            });
        }
        let (body, body_file) = match file.inline {
            Some(body) => (body, None),
            None => (
                Vec::new(),
                Some(StaticFileBody {
                    path: target.to_owned(),
                    len: file.len,
                }),
            ),
        };
        Ok(StaticResponse {
            status: 200,
            headers,
            body,
            body_file,
        })
    }

    async fn serve_index<P, R>(
        &self,
        request: &StaticRequest,
        target: &str,
        document: IndexDocument,
        peer: &P,
        renderer: &R,
        signal: &dyn AbortSignal,
    ) -> Result<StaticResponse, ServeError>
    where
        P: PeerScope + ?Sized,
        R: IndexRenderer<P> + ?Sized,
    {
        let source = match document {
            IndexDocument::Shell => &self.dist_index,
            IndexDocument::PluginRuntime => target,
        };
        let bytes = match fs::read(source).await {
            Ok(bytes) => bytes,
            Err(error) if is_static_miss(&error) => return Ok(StaticResponse::empty(404)),
            Err(error) => return Err(ServeError::Io(error)),
        };
        throw_if_request_aborted(signal)?;
        // Node's utf8 read decoding replaces malformed byte sequences with
        // U+FFFD rather than rejecting the shell document.
        let html = String::from_utf8_lossy(&bytes);

        throw_if_request_aborted(signal)?;
        if peer.is_disposed() {
            return Err(ServeError::PeerDisposed);
        }
        let asked = |flag: &str| {
            document == IndexDocument::PluginRuntime
                && request
                    .url
                    .query_pairs()
                    .any(|(name, value)| name == flag && value == "1")
        };
        let rendered = if asked("standaloneSurface") {
            html.into_owned()
        } else {
            renderer
                .render_index(&html, peer)
                .await
                .map_err(ServeError::Render)?
        };
        let body = match document {
            IndexDocument::Shell => insert_document_base(&rendered).into_bytes(),
            IndexDocument::PluginRuntime if asked("embedded") => {
                lead_with_frame_script(&lead_with_own_base(&rendered)).into_bytes()
            }
            IndexDocument::PluginRuntime => lead_with_own_base(&rendered).into_bytes(),
        };
        let headers = vec![
            ("content-type".to_owned(), HTML_MIME.to_owned()),
            ("cache-control".to_owned(), "no-cache".to_owned()),
        ];
        if request.method == Method::Head {
            return Ok(StaticResponse {
                status: 200,
                headers,
                body: Vec::new(),
                body_file: None,
            });
        }
        Ok(StaticResponse {
            status: 200,
            headers,
            body,
            body_file: None,
        })
    }
}

/// Inline-file cap for static assets. Files above this size are hashed in
/// fixed-size chunks and streamed by the transport owner; files at or below it
/// retain the original single-response byte representation.
const INLINE_STATIC_FILE_BYTES: usize = 256 * 1024;
const STATIC_FILE_CHUNK_BYTES: usize = 64 * 1024;

struct StaticFileBytes {
    len: u64,
    etag: String,
    inline: Option<Vec<u8>>,
}

async fn read_file_bounded(path: &str) -> io::Result<StaticFileBytes> {
    let mut file = fs::File::open(path).await?;
    let metadata_len = file.metadata().await?.len();
    let mut hasher = Sha1::new();
    let mut chunk = vec![0; STATIC_FILE_CHUNK_BYTES];
    let mut inline = (metadata_len <= INLINE_STATIC_FILE_BYTES as u64).then(Vec::new);
    let mut len = 0_u64;
    loop {
        let read = file.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
        len += read as u64;
        if let Some(bytes) = inline.as_mut() {
            if bytes.len() + read <= INLINE_STATIC_FILE_BYTES {
                bytes.extend_from_slice(&chunk[..read]);
            } else {
                inline = None;
            }
        }
    }
    let digest = hasher.finalize();
    Ok(StaticFileBytes {
        len,
        etag: base64url_without_padding(&digest),
        inline,
    })
}

/// Insert the exact document base after the first `<head>` opening tag matched
/// by the oracle regex `/<head(?:\s[^>]*)?>/i`. Documents without a matching
/// opening tag are returned unchanged.
pub fn insert_document_base(html: &str) -> String {
    insert_base_href(html, "./")
}

/// Move the plugin runtime page's own `<base>` to right after its `<head>`
/// opening tag. The page lives under `/gpui/` and addresses plugins from the
/// origin root, and the rendered injections (boot manifest, preloads, the
/// module loader script) precede its base: left in place they resolve against
/// `/gpui/` and fail. A page without a base, or without a `<head>`, is
/// returned unchanged.
fn lead_with_own_base(html: &str) -> String {
    let Some(head_end) = find_head_open_end(html) else {
        return html.to_owned();
    };
    let Some(offset) = html[head_end..].find("<base") else {
        return html.to_owned();
    };
    let start = head_end + offset;
    let Some(close) = html[start..].find('>') else {
        return html.to_owned();
    };
    let tag = &html[start..=start + close];
    let mut output = String::with_capacity(html.len());
    output.push_str(&html[..head_end]);
    output.push_str(tag);
    output.push_str(&html[head_end..start]);
    output.push_str(&html[start + close + 1..]);
    output
}

/// The browser version shows the plugin page in an iframe, and nothing but the
/// page itself can run a script there before the injected ones.
fn lead_with_frame_script(html: &str) -> String {
    let Some(head_end) = find_head_open_end(html) else {
        return html.to_owned();
    };
    let base = html[head_end..].strip_prefix("<base").and_then(|rest| rest.find('>'));
    let start = head_end + base.map_or(0, |close| "<base".len() + close + 1);
    let (before, after) = html.split_at(start);
    format!("{before}<script src=\"/gpui/plugin-frame.js\"></script>{after}")
}

/// Insert `<base href="{href}">` right after the first `<head>` opening tag.
fn insert_base_href(html: &str, href: &str) -> String {
    let Some(end) = find_head_open_end(html) else {
        return html.to_owned();
    };
    let mut output = String::with_capacity(html.len() + 16 + href.len());
    output.push_str(&html[..end]);
    output.push_str("<base href=\"");
    output.push_str(href);
    output.push_str("\">");
    output.push_str(&html[end..]);
    output
}

/// Hash-addressed build artifacts contain a final hyphenated content digest
/// and may be cached immutably. Un-hashed compatibility files continue to
/// revalidate through their weak ETag.
pub fn is_hash_addressed(path: &str) -> bool {
    let Some(file) = path.rsplit(['/', '\\']).next() else {
        return false;
    };
    let Some((stem, _extension)) = file.rsplit_once('.') else {
        return false;
    };
    stem.rsplit('-').next().is_some_and(|digest| {
        digest.len() >= 8
            && digest
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    })
}

fn find_head_open_end(html: &str) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut index = 0;
    while index + 5 <= bytes.len() {
        if bytes[index..index + 5].eq_ignore_ascii_case(b"<head") {
            let after = index + 5;
            if bytes.get(after) == Some(&b'>') {
                return Some(after + 1);
            }
            if after < bytes.len() {
                let ch = html[after..].chars().next()?;
                if js_regex_whitespace(ch) {
                    let mut cursor = after + ch.len_utf8();
                    while cursor < bytes.len() {
                        if bytes[cursor] == b'>' {
                            return Some(cursor + 1);
                        }
                        cursor += 1;
                    }
                }
            }
        }
        index += 1;
    }
    None
}

fn js_regex_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'..='\u{000d}'
            | '\u{0020}'
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

fn throw_if_request_aborted(signal: &dyn AbortSignal) -> Result<(), ServeError> {
    if signal.is_aborted() {
        Err(ServeError::RequestAborted)
    } else {
        Ok(())
    }
}

/// Strict `decodeURIComponent`: malformed percent escapes and ill-formed UTF-8
/// reject; plus signs remain plus signs because this is not form decoding.
pub fn strict_decode_uri_component(input: &str) -> Result<String, ServeError> {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            decoded.push(bytes[index]);
            index += 1;
            continue;
        }
        if index + 2 >= bytes.len() {
            return Err(ServeError::MalformedPathEscape);
        }
        let Some(high) = hex_value(bytes[index + 1]) else {
            return Err(ServeError::MalformedPathEscape);
        };
        let Some(low) = hex_value(bytes[index + 2]) else {
            return Err(ServeError::MalformedPathEscape);
        };
        decoded.push((high << 4) | low);
        index += 3;
    }
    String::from_utf8(decoded).map_err(|_| ServeError::MalformedPathEscape)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn base64url_without_padding(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut chunks = bytes.chunks_exact(3);
    for chunk in &mut chunks {
        let value = u32::from(chunk[0]) << 16 | u32::from(chunk[1]) << 8 | u32::from(chunk[2]);
        output.push(TABLE[(value >> 18) as usize & 63] as char);
        output.push(TABLE[(value >> 12) as usize & 63] as char);
        output.push(TABLE[(value >> 6) as usize & 63] as char);
        output.push(TABLE[value as usize & 63] as char);
    }
    match chunks.remainder() {
        [one] => {
            let value = u32::from(*one) << 16;
            output.push(TABLE[(value >> 18) as usize & 63] as char);
            output.push(TABLE[(value >> 12) as usize & 63] as char);
        }
        [one, two] => {
            let value = u32::from(*one) << 16 | u32::from(*two) << 8;
            output.push(TABLE[(value >> 18) as usize & 63] as char);
            output.push(TABLE[(value >> 12) as usize & 63] as char);
            output.push(TABLE[(value >> 6) as usize & 63] as char);
        }
        [] => {}
        _ => unreachable!("chunks_exact remainder cannot exceed two bytes"),
    }
    output
}

fn is_static_miss(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory | io::ErrorKind::IsADirectory
    ) || unix_static_miss(error)
}

#[cfg(unix)]
fn unix_static_miss(error: &io::Error) -> bool {
    // ENOENT, ENOTDIR, and EISDIR on the Unix platforms supported by the
    // TypeScript oracle. Rust's ErrorKind normalization covers most cases;
    // these raw values keep parity where a platform leaves the kind opaque.
    matches!(error.raw_os_error(), Some(2 | 20 | 21))
}

#[cfg(not(unix))]
fn unix_static_miss(_error: &io::Error) -> bool {
    false
}

#[cfg(test)]
mod tests;
