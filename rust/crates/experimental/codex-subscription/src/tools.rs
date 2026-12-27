//! Subscription wire formats and fallback policy. codex-search.js:33–70,106–119,170–212;
//! codex-fetch.js:58–124,149–184; fetch-chain.js:4–21.
use base64::{Engine, engine::general_purpose::STANDARD};
use dsh_llm_llm_pi_ai::units::u084b::codex_handle;
use serde_json::{Value, json};
use std::collections::HashSet;
use url::Url;
pub const SEARCH: &str = "web_search";
pub const FETCH: &str = "web_fetch";
pub const IMAGE: &str = "codex_image_generate";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Auth,
    Invalid,
    Denied,
    Unavailable,
    Timeout,
    Service,
    Malformed,
    Changed,
}
impl Fault {
    pub fn code(self) -> &'static str {
        match self {
            Self::Auth => "WEB_PROVIDER_CREDENTIAL_MISSING",
            Self::Unavailable => "WEB_PROVIDER_UNAVAILABLE",
            Self::Denied => "WEB_PERMISSION_DENIED",
            Self::Timeout => "WEB_FETCH_TIMEOUT",
            Self::Invalid => "INVALID_ARGS",
            Self::Changed => "SESSION_CHANGED",
            Self::Malformed | Self::Service => "WEB_PROVIDER_ERROR",
        }
    }
}
/// A fault with what to tell the model about it. Without a message the caller
/// uses its localized copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub fault: Fault,
    pub message: Option<String>,
}
impl Failure {
    pub fn new(fault: Fault, message: impl Into<String>) -> Self {
        Self {
            fault,
            message: Some(message.into()),
        }
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(Fault::Invalid, message)
    }
}
impl From<Fault> for Failure {
    fn from(fault: Fault) -> Self {
        Self {
            fault,
            message: None,
        }
    }
}
pub(crate) fn http(raw: &str) -> Option<Url> {
    let u = Url::parse(raw).ok()?;
    (raw.len() <= 8192
        && matches!(u.scheme(), "http" | "https")
        && u.username().is_empty()
        && u.password().is_none())
    .then_some(u)
}
fn command(input: &str, session: &str, model: &str, live: bool, commands: Value) -> Value {
    json!({"id":session,"model":model,"input":input,"commands":commands,"settings":{"allowed_callers":["direct"],"external_web_access":live},"max_output_tokens":4096})
}
pub(crate) fn search_command(query: &str, session: &str, model: &str, mode: &str) -> Value {
    let commands = json!({"search_query":[{"q":query}],"response_length":"short"});
    command(query, session, model, mode == "live", commands)
}
pub(crate) fn fetch_command(url: &str, session: &str, model: &str) -> Value {
    let commands = json!({"open":[{"ref_id":url}],"response_length":"long"});
    command(url, session, model, true, commands)
}
fn compact(v: &Value) -> Option<String> {
    let s = v.as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
    (!s.is_empty()).then_some(s)
}
// capability-settings.js:23–32. Match hostname labels, never URL substrings.
pub fn domains(value: &Value) -> Option<Vec<String>> {
    let mut out = vec![];
    for entry in value.as_array().filter(|list| list.len() <= 20)? {
        let raw = entry.as_str()?;
        if raw.encode_utf16().count() > 253
            || !raw
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-'))
        {
            return None;
        }
        let host = Url::parse(&format!("https://{raw}"))
            .ok()?
            .host_str()?
            .to_ascii_lowercase();
        if !host.contains('.')
            || host.split('.').any(|part| {
                part.is_empty()
                    || part.starts_with('-')
                    || part.ends_with('-')
                    || !part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return None;
        }
        if !out.contains(&host) {
            out.push(host);
        }
    }
    Some(out)
}
/// `None` when the answer does not have the service's shape.
pub(crate) fn filtered_search(v: &Value, domains: &Value) -> Option<Value> {
    let allowed = self::domains(domains)?;
    let mut result = search(v)?;
    if !allowed.is_empty() {
        result["sources"].as_array_mut()?.retain(|row| {
            row["url"].as_str().and_then(http).is_some_and(|url| {
                url.host_str().is_some_and(|host| {
                    allowed.iter().any(|d| {
                        host == d
                            || host
                                .strip_suffix(d.as_str())
                                .is_some_and(|prefix| prefix.ends_with('.'))
                    })
                })
            })
        });
    }
    Some(result)
}
fn search(v: &Value) -> Option<Value> {
    let mut seen = HashSet::new();
    let mut sources = vec![];
    for item in v["results"].as_array()? {
        let Some(raw) = item["url"].as_str() else {
            continue;
        };
        let Some(u) = http(raw) else { continue };
        if !seen.insert(raw) {
            continue;
        }
        let mut source = json!({"url":raw,"title":compact(&item["title"]).or_else(||u.host_str().map(str::to_owned))});
        if let Some(s) = compact(&item["snippet"]) {
            source["snippet"] = json!(s);
        }
        if let Some(date) = compact(&item["published_at"]).or_else(|| compact(&item["publishedAt"]))
        {
            source["publishedAt"] = json!(if date.chars().count() > 64 {
                date.chars().take(63).chain(['…']).collect::<String>()
            } else {
                date
            });
        }
        sources.push(source);
    }
    Some(json!({"sources":sources,"truncated":false}))
}

/// What the service made of one page (codex-fetch.js:87–136).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Page {
    Read(Value),
    /// The service's own bare "Internal Error", worth one more attempt.
    Transient,
    TimedOut,
    Refused,
    /// "URL is not accessible via this tool."
    Inaccessible,
    Unreadable,
}

pub(crate) fn page(v: &Value) -> Page {
    let output = v["output"].as_str().unwrap_or_default();
    let head = output.lines().next().unwrap_or_default().trim();
    let lower = output.to_ascii_lowercase();
    let mentions = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    let meta: String = output.chars().take(1024).collect();
    let source = v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["type"] != "error" && r["title"] != "Internal Error")
        .find_map(|r| http(r["url"].as_str()?));
    let sourced = source.is_some();
    let url = source.or_else(|| {
        if !meta.contains("Content type:") || !meta.contains("Source: open(") {
            return None;
        }
        http(head.strip_suffix(')')?.rsplit_once(" (")?.1)
    });
    // `/^Internal Error(?:\s|\(|$)/i`, and the bare form with empty brackets.
    let rest = head
        .get(..14)
        .filter(|start| start.eq_ignore_ascii_case("internal error"))
        .map(|_| &head[14..]);
    let internal =
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(|c: char| c == '(' || c.is_whitespace()));
    const REFUSALS: [&str; 5] = ["not safe", "blocked", "robots", "forbidden", "access denied"];
    let url = match url {
        Some(url) if !internal && !output.trim().is_empty() => url,
        _ => {
            let bare = rest.is_some_and(|rest| {
                let rest: String = rest.split_whitespace().collect();
                rest.is_empty() || rest == "()"
            });
            let refused = mentions(&REFUSALS);
            return if !sourced
                && bare
                && !refused
                && !mentions(&["non-retryable", "not accessible"])
            {
                Page::Transient
            } else if internal && lower.lines().any(timed_out) {
                Page::TimedOut
            } else if refused {
                Page::Refused
            } else if internal && lower.lines().any(inaccessible) {
                Page::Inaccessible
            } else {
                Page::Unreadable
            };
        }
    };
    let total = meta
        .split_once("Total lines: ")
        .and_then(|(_, s)| s.split_whitespace().next()?.parse::<usize>().ok())
        .unwrap_or(0);
    let shown = output
        .lines()
        .filter_map(|s| {
            s.strip_prefix('L')?
                .split_once(':')?
                .0
                .parse::<usize>()
                .ok()
        })
        .collect::<HashSet<_>>()
        .len();
    let content: String = output.chars().take(64000).collect();
    Page::Read(
        json!({"url":url.as_str(),"statusCode":200,"truncated":content.len()<output.len()||(shown>0&&shown<total),"body":{"kind":"text","content":content}}),
    )
}
/// `Failed to fetch …: (408) Timeout fetching`, lowercase.
fn timed_out(line: &str) -> bool {
    line.strip_prefix("failed to fetch ").is_some_and(|rest| {
        rest.match_indices("timeout fetching").any(|(at, _)| {
            let before = rest[..at].trim_end();
            before
                .strip_suffix(')')
                .and_then(|code| code.rsplit_once('('))
                .is_some_and(|(start, code)| {
                    !code.is_empty()
                        && code.bytes().all(|b| b.is_ascii_digit())
                        && start.trim_end().ends_with(':')
                })
        })
    })
}
/// `URL https://… is not accessible via this tool.`, lowercase.
fn inaccessible(line: &str) -> bool {
    line.strip_prefix("url").is_some_and(|rest| {
        rest.split_once(" is not accessible via this tool.")
            .is_some_and(|(url, _)| {
                url.is_empty()
                    || (url.starts_with(" http://") || url.starts_with(" https://"))
                        && !url[1..].contains(char::is_whitespace)
            })
    })
}
// codex-image-decode.js:36–54,194–203 and image-models.js:2–20.
pub const IMAGE_MODELS: &[&str] = &[
    "gpt-image-2",
    "gpt-image-2.5-flare",
    "gpt-image-2.5-sunburst",
    "gpt-image-2.6-flare",
    "gpt-image-2.6-sunburst",
];
/// Whether an image model accepts a quality (image-models.js:3–22).
pub fn image_quality(model: &str, quality: &str) -> bool {
    matches!(quality, "auto" | "low" | "medium" | "high")
        || (model != "gpt-image-2" && matches!(quality, "xhigh" | "max"))
}
/// The request for one image. Values the model omits come from the user's
/// image settings.
pub fn generation(args: &Value, settings: &Value) -> Result<Value, Failure> {
    let field = |key: &str| {
        args[key]
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    };
    let prompt =
        field("prompt").ok_or_else(|| Failure::invalid("prompt must be a non-empty string"))?;
    if args.as_object().is_none_or(|m| {
        m.iter().any(|(k, v)| {
            !v.is_string()
                || !matches!(
                    k.as_str(),
                    "prompt" | "model" | "size" | "quality" | "background"
                )
        })
    }) {
        return Err(Failure::invalid("Invalid image options"));
    }
    let preferred = settings["imageModel"]
        .as_str()
        .filter(|model| IMAGE_MODELS.contains(model))
        .unwrap_or(IMAGE_MODELS[0]);
    let model = field("model").unwrap_or(preferred);
    if !IMAGE_MODELS.contains(&model) {
        return Err(Failure::invalid("Unknown image model"));
    }
    let quality = match field("quality") {
        Some(quality) => quality,
        None => settings["imageQuality"]
            .as_str()
            .filter(|quality| image_quality(preferred, quality))
            .unwrap_or("auto"),
    };
    if !image_quality(model, quality) {
        return Err(Failure::invalid(format!("Unsupported quality for {model}")));
    }
    let background = field("background").unwrap_or("auto");
    if !matches!(background, "auto" | "transparent" | "opaque") {
        return Err(Failure::invalid(
            "background must be auto, transparent, or opaque",
        ));
    }
    let size = field("size").unwrap_or("auto");
    let valid = |size: &str| {
        let (w, h) = size.split_once('x')?;
        let (w, h) = (w.parse::<u32>().ok()?, h.parse::<u32>().ok()?);
        (w.max(h) <= 3840
            && w % 16 == 0
            && h % 16 == 0
            && w.max(h) <= 3 * w.min(h)
            && (655_360..=8_294_400).contains(&(w * h)))
        .then_some(())
    };
    if size != "auto" && valid(size).is_none() {
        return Err(Failure::invalid(
            "size must be auto or a valid GPT Image 2 widthxheight resolution",
        ));
    }
    Ok(json!({"prompt":prompt,"model":model,"quality":quality,"size":size,"background":background}))
}
/// The image in a response, no larger than `maximum` bytes.
pub fn decode(response: &Value, gif: bool, maximum: u64) -> Result<Vec<u8>, Failure> {
    let format = if gif { "GIF" } else { "PNG" };
    let malformed = |message: String| Failure::new(Fault::Malformed, message);
    let encoded = response
        .pointer("/data/0/b64_json")
        .and_then(Value::as_str)
        .map(str::trim)
        .ok_or_else(|| malformed("Codex returned no image data".into()))?;
    let padding = encoded.bytes().rev().take_while(|b| *b == b'=').count() as u64;
    if (encoded.len() as u64 / 4 * 3).saturating_sub(padding) > maximum {
        return Err(malformed("Codex image exceeds the image size limit".into()));
    }
    let bytes = STANDARD
        .decode(encoded)
        .ok()
        .filter(|bytes| !bytes.is_empty())
        .ok_or_else(|| malformed(format!("Codex returned an invalid base64 {format}")))?;
    if gif {
        crate::images::gif_dimensions(&bytes)
            .map_err(|_| malformed("Codex did not return a valid animated GIF".into()))?;
    } else if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(malformed("Codex returned an invalid PNG".into()));
    }
    Ok(bytes)
}
pub fn asset_id() -> String {
    format!("img_{}", codex_handle().replace('-', ""))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands_and_sources() {
        let body = search_command("q", "s", "m", "cached");
        assert_eq!(body["settings"]["external_web_access"], false);
        assert_eq!(
            fetch_command("https://example.org/", "s", "m")["settings"]["external_web_access"],
            true
        );
        assert!(http("https://user@example.org").is_none());
        let long = "9".repeat(65);
        let s = search(
            &json!({"results":[{"url":"https://example.org","snippet":" a   b ","published_at":long},{"url":"https://example.org"},{"url":"file:///tmp"}]}),
        )
        .unwrap();
        assert_eq!(
            s["sources"],
            json!([{"url":"https://example.org","title":"example.org","snippet":"a b","publishedAt":format!("{}…", "9".repeat(63))}])
        );
        assert!(search(&json!({})).is_none());
    }
    // tests/codex-fetch.test.mjs.
    #[test]
    fn pages_are_read_retried_or_refused() {
        let at = |output: &str| page(&json!({"output":output}));
        assert_eq!(at("Internal Error ()"), Page::Transient);
        assert_eq!(at("Internal Error\nrobots blocked"), Page::Refused);
        assert_eq!(at("Internal Error ()\nnon-retryable"), Page::Unreadable);
        assert_eq!(
            at("Internal Error (1)\nFailed to fetch https://a.test/blocked: (408) Timeout fetching"),
            Page::TimedOut
        );
        assert_eq!(
            at("Internal Error\nURL https://a.test is not accessible via this tool. x"),
            Page::Inaccessible
        );
        assert_eq!(at("Example, about an access denied page"), Page::Refused);
        assert_eq!(at(""), Page::Unreadable);
        let read = at("Example (https://example.org/)\nContent type: text/html\nSource: open(1)\nTotal lines: 12\nL1: a blocked word");
        let Page::Read(read) = read else {
            panic!("{read:?}")
        };
        assert_eq!((&read["url"], &read["truncated"]), (&json!("https://example.org/"), &json!(true)));
    }
    #[test]
    fn search_domains_are_normalized_and_label_bounded() {
        let list = json!(["EXAMPLE.test", "example.test", "bücher.test"]);
        assert_eq!(
            domains(&list),
            Some(vec!["example.test".into(), "xn--bcher-kva.test".into()])
        );
        let rows = json!({"results":[{"url":"https://example.test"},{"url":"https://a.example.test"},{"url":"https://notexample.test"},{"url":"https://example.test.evil"}]});
        assert_eq!(
            filtered_search(&rows, &list).unwrap()["sources"]
                .as_array()
                .map(Vec::len),
            Some(2)
        );
        for bad in [
            "*",
            "https://example.test",
            ".test",
            "example.test/path",
            "test",
            "a-.test",
        ] {
            assert!(domains(&json!([bad])).is_none());
        }
    }
    #[test]
    fn image_settings_fill_what_the_model_omits() -> Result<(), Failure> {
        let settings = json!({"imageModel":"gpt-image-2.5-flare","imageQuality":"max"});
        let body = generation(&json!({"prompt":" a "}), &settings)?;
        assert_eq!(
            (&body["prompt"], &body["model"], &body["quality"]),
            (&json!("a"), &json!("gpt-image-2.5-flare"), &json!("max"))
        );
        // The default model has no "max", so the setting cannot apply to it.
        let body = generation(&json!({"prompt":"a"}), &json!({"imageQuality":"max"}))?;
        assert_eq!(body["quality"], "auto");
        Ok(())
    }
    #[test]
    fn image_rejects_lossy_substitution() {
        let none = json!({});
        assert!(generation(&json!({"prompt":"a","size":"1536x1024"}), &none).is_ok());
        for bad in [
            json!({"prompt":"a","quality":"max"}),
            json!({"prompt":"a","gif":{}}),
            json!({"prompt":"a","referenceImages":[]}),
            json!({"prompt":"a","size":"999x999"}),
            json!({"prompt":"a","model":"other"}),
        ] {
            assert!(generation(&bad, &none).is_err_and(|f| f.fault == Fault::Invalid));
        }
        assert_eq!(asset_id().len(), 36);
    }
}
