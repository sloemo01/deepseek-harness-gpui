//! original-image-download.js:20–44. Read only after a deliberate click.
use super::super::{Hero, message_images, steps::Member};
use gpui::{AnyElement, App, WeakEntity};
use serde_json::{Value, json};
/// The stored bytes of a generated image, in order and complete.
pub(crate) async fn read(session: &str, original: &Value) -> Result<Vec<u8>, ()> {
    let size = original["bytes"]
        .as_u64()
        .filter(|n| (1..=48 * 1024 * 1024).contains(n))
        .ok_or(())? as usize;
    let mut data = Vec::with_capacity(size);
    while data.len() < size {
        let payload =
            json!({"sessionId":session,"assetId":original["assetId"],"offset":data.len()});
        let response: Value = crate::transport::unary_result_within(
            "codexSubscription/image.original.chunk",
            json!({"payload":payload}),
            6 * 1024 * 1024,
        )
        .await
        .map_err(|_| ())?
        .ok_or(())?;
        let chunk = &response["value"];
        if response["ok"] != true || &chunk["ref"] != original || chunk["offset"] != data.len() {
            return Err(());
        }
        let bytes =
            crate::platform::base64_decode(chunk["encoded"].as_str().ok_or(())?).ok_or(())?;
        if bytes.len() != (size - data.len()).min(4 * 1024 * 1024) {
            return Err(());
        }
        data.extend(bytes);
        if chunk["done"] != (data.len() == size) {
            return Err(());
        }
    }
    Ok(data)
}
/// The picture under the row of the call that made it, while its turn runs.
pub(crate) fn preview(
    m: &Member,
    session: Option<&str>,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    (!m.step.generated.is_empty())
        .then(|| message_images::gallery(&m.key, &m.step.generated, session, hero, cx))
}
