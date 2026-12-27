//! New chat and Fork as a plugin changed them: the original answers its page
//! with `ctx.sessionController`, whose `create` and `fork` plugins replace.
//! A plugin's own calls go to the app's methods, which the replacement
//! usually ends in.
use super::*;
use dsh_cordis::js_bridge::JsCompatFacade;

/// The answer of the plugin that replaced `method`, or `None` when none did.
pub(super) async fn answer(plugins: Option<&JsCompatFacade>, method: &str, request: &Value) -> Result<Option<Value>, RemoteFailure> {
    let Some(plugins) = plugins else { return Ok(None) };
    let Some(mut answer) = plugins.bridge().call_replaced_session_method(method, request).await.map_err(internal)? else {
        return Ok(None);
    };
    let failure = &answer["failure"];
    if let Some(code) = failure["code"].as_str() {
        let details = failure["details"].as_object().cloned().unwrap_or_default();
        return Err(RemoteFailure::with_details(code, failure["message"].as_str().unwrap_or_default(), details));
    }
    Ok(Some(answer["value"].take()))
}
