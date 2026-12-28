//! Native tool registrations are scoped to subscription turns. Never replace a profile tool.
use super::*;
use dsh_attachment_attachment::units::u009a::{ImageMediaType, SaveImageAttachment};
use dsh_core_tools::units::u022a::ToolConditionGuard;
use dsh_experimental_codex_subscription::{
    Subscription, images, original,
    tools::{self, Failure, Fault, IMAGE},
};
use dsh_interaction_user_approval::units::u009c::ApprovalService;
#[path = "codex_connectors.rs"]
mod connectors;
#[path = "codex_preferences.rs"]
mod preferences;
#[path = "codex_sketch.rs"]
mod sketches;
pub(super) type Bindings = Vec<(ToolRegistration, ToolConditionGuard)>;
#[derive(Clone)]
struct Services {
    host: Arc<Subscription>,
    store: Arc<dyn AttachmentStore>,
    root: PathBuf,
}
/// Whether the subscription's tools serve the model this agent uses now. With
/// "other models" off they are limited to the subscription's own models.
fn serves(host: &Subscription, agent: &dsh_core_agent::Agent) -> bool {
    host.tool_settings()["otherModels"] != "off"
        || agent
            .model_current()
            .is_some_and(|model| model.provider == dsh_experimental_codex_subscription::PROVIDER)
}
impl Services {
    fn failure(&self, failure: impl Into<Failure>) -> HarnessError {
        let failure = failure.into();
        let message = failure.message.unwrap_or_else(|| {
            self.host.tool_message(match failure.fault {
                Fault::Auth => "needSignIn",
                Fault::Changed => "failed_account_mismatch",
                _ => "imageFailed",
            })
        });
        HarnessError::named("SubscriptionError", message, failure.fault.code())
    }
    async fn image(
        &self,
        args: Value,
        agent: &dsh_core_agent::Agent,
        call: &str,
    ) -> Result<Value, HarnessError> {
        self.produce(args, agent, call)
            .await
            .map_err(|failure| self.failure(failure))
    }
    async fn produce(
        &self,
        mut args: Value,
        agent: &dsh_core_agent::Agent,
        call: &str,
    ) -> Result<Value, Failure> {
        let owner = agent.id().as_str().to_owned();
        let limits = self.store.image_limits();
        let fields = args.as_object_mut().ok_or(Fault::Invalid)?;
        // An empty list means a new image, not an edit without references.
        let refs = fields
            .remove("referenceImages")
            .filter(|refs| refs.as_array().is_none_or(|refs| !refs.is_empty()));
        let gif = fields.remove("gif");
        let (media_type, format) = if gif.is_some() {
            (ImageMediaType::Gif, "GIF")
        } else {
            (ImageMediaType::Png, "PNG")
        };
        let enabled = || {
            let (feature, name) = if refs.is_some() {
                ("imageEditing", "editing")
            } else {
                ("imageGeneration", "generation")
            };
            (self.host.tool_settings()[feature] == true)
                .then_some(())
                .ok_or_else(|| {
                    Failure::new(
                        Fault::Unavailable,
                        format!("Image {name} is disabled in subscription settings"),
                    )
                })
        };
        enabled()?;
        let mut body = tools::generation(&args, &self.host.tool_settings())?;
        if let Some(gif) = &gif {
            if refs.is_some() {
                return Err(Failure::invalid(
                    "Animated GIF editing is not supported on the Codex subscription route",
                ));
            }
            images::animation(gif, &mut body)?;
        }
        if !limits.media_types.contains(&media_type) {
            return Err(Failure::new(
                Fault::Unavailable,
                format!("This DSH installation does not accept {format} image attachments"),
            ));
        }
        if let Some(refs) = &refs {
            let selected = {
                let messages = agent
                    .session()
                    .derive_messages()
                    .map_err(|_| Fault::Denied)?;
                images::references(refs, &messages)?
            };
            let mut total = 0u64;
            let mut inputs = Vec::new();
            for reference in selected {
                let reference = serde_json::from_value(reference).map_err(|_| {
                    Failure::invalid("referenceImages contains an invalid image reference")
                })?;
                let stored = self.store.read_image(&reference).await.map_err(|error| {
                    Failure::new(
                        Fault::Denied,
                        format!("A reference image could not be read: {error}"),
                    )
                })?;
                total = total.saturating_add(stored.data.len() as u64);
                if total > limits.max_message_image_bytes {
                    return Err(Failure::invalid(
                        "referenceImages exceed the DSH message image limit",
                    ));
                }
                inputs.push(images::encode(
                    stored.reference.media_type.as_str(),
                    &stored.data,
                ));
            }
            body["images"] = Value::Array(inputs);
        }
        enabled()?;
        if !serves(&self.host, agent) {
            return Err(Fault::Changed.into());
        }
        let (model, size) = (body["model"].clone(), body["size"].clone());
        let image = self
            .host
            .generate_image(
                call,
                body,
                limits.max_message_image_bytes.min(limits.max_image_bytes),
            )
            .await?;
        let save = SaveImageAttachment {
            data: image.data.into(),
            name: Some(format!(
                "codex-generated.{}",
                format.to_ascii_lowercase()
            )),
            media_type,
        };
        let preview = self.store.save_image(save.clone()).await.map_err(|error| {
            Failure::new(
                Fault::Malformed,
                format!("The generated image could not be added to this chat: {error}"),
            )
        })?;
        let root = self.root.clone();
        let (original, path) = tokio::task::spawn_blocking(move || {
            let record = original::save(&root, &owner, &save.data)?;
            let path = original::path(&root, &owner, &record)?;
            Ok::<_, Fault>((record, path))
        })
        .await
        .unwrap_or(Err(Fault::Service))
        .map_err(|fault| {
            Failure::new(fault, "The original of the generated image could not be saved")
        })?;
        let mut result = json!({
            "requestedModel": model,
            "requestedSize": size,
            "image": preview,
            "size": format!("{}x{}", original["width"], original["height"]),
            "original": original,
            "localPath": path,
        });
        for (key, value) in [
            ("reportedModel", image.model),
            ("background", image.background),
            ("quality", image.quality),
        ] {
            if let Some(value) = value {
                result[key] = json!(value);
            }
        }
        Ok(result)
    }
}
/// What the model reads beside the image: its real size and where the original is.
fn image_caption(value: &Value) -> String {
    let label = match value["size"].as_str() {
        Some(size) => format!("Generated a {size} image."),
        None => "Generated an image.".to_owned(),
    };
    let Some(path) = value["localPath"].as_str() else {
        return label;
    };
    let format = if value["original"]["mediaType"] == "image/gif" {
        "GIF"
    } else {
        "PNG"
    };
    format!(
        "{label}\nOriginal {format} saved on the DSH host at: {}. Read this file or copy it to the workspace with the matching extension; this host path is not a browser URL. The image is already shown to the user, so do not embed it again; copy it rather than move it, and leave the original in place unless the user asks you to delete it.",
        json!(path)
    )
}
fn image_parameters() -> Value {
    json!({
        "model": {"type":"string","enum":tools::IMAGE_MODELS,"description":"Optional image engine, independent of the conversation model. Defaults to the user image setting. Flare and Sunburst are experimental request options; override only when explicitly requested. Never silently retry with another model."},
        "prompt": {"type":"string","required":true,"description":"Write a self-contained prompt with the intended use, subject, and relevant composition or style. Preserve exact requested text. Label each selected image by position and role (e.g. subject from image 1, palette from image 2). For edits state the change and what must stay, also on follow-ups. Add only details that support the request."},
        "size": {"type":"string","description":"Omit for automatic sizing. For an explicit aspect ratio, use valid pixel dimensions, e.g. 1536x1024 for landscape or 1024x1536 for portrait. Put framing instructions in the prompt."},
        "quality": {"type":"string","enum":["auto","low","medium","high","xhigh","max"],"description":"Omit to use the configured image quality. Set only when the user requests a different quality for this image."},
        "background": {"type":"string","enum":["auto","transparent","opaque"],"description":"Optional background mode. Request transparent only when the user needs transparency."},
        "gif": {"type":"object","additionalProperties":false,"description":"Only for an explicit request for a new animated GIF. Availability depends on the subscription service. Never replace an unavailable GIF with a static image.","properties":{
            "frameCount":{"type":"integer","description":"2–16 frames, defaults to 6."},
            "frameDurationMs":{"type":"integer","description":"20–655350 milliseconds, defaults to 150."}}},
        "referenceImages": {"type":"array","description":"Select 1-5 images for reference-guided creation or edits. Use attachmentId for a session image. For a local reference, inspect the chosen file with read_image first and use its attachmentId or the exact path from that call. Mix sources in prompt order; never drop an invalid reference.","items":{"type":"object","additionalProperties":false,"properties":{
            "attachmentId":{"type":"string","description":"Copy the complete attachmentId from the image block or read_image result: sha256:<64 lowercase hex>. Never pass a workspace path, absolute path, or filename. A bare 64-character hex digest is accepted and normalized to sha256:<64 lowercase hex>."},
            "filePath":{"type":"string","description":"Alternative to attachmentId for a local file. Use file_path from your completed read_image call or the path shown in its image result."},
            "mediaType":{"type":"string"},"bytes":{"type":"integer"},"width":{"type":"integer"},"height":{"type":"integer"},"name":{"type":"string"},
            "originalDimensions":{"type":"object","additionalProperties":false,"properties":{"width":{"type":"integer"},"height":{"type":"integer"}}}}}},
    })
}
fn image_presentation(value: &Value) -> Value {
    let mut meta = json!({"kind":"codex-subscription-image","schemaVersion":1,"original":value["original"]});
    for key in ["requestedModel", "reportedModel", "requestedSize"] {
        if value[key].is_string() {
            meta[key] = value[key].clone();
        }
    }
    meta
}
pub(super) fn register(
    registry: &ToolRegistry,
    host: Arc<Subscription>,
    store: Arc<dyn AttachmentStore>,
    root: PathBuf,
    approval: Option<Arc<ApprovalService>>,
    settings: SettingsBackend,
) -> Result<Bindings, String> {
    let mut registrations = connectors::register(registry, &host, approval.clone())?;
    registrations.extend(preferences::register(registry, &host, approval, settings)?);
    registrations.extend(sketches::register(registry, &host, &store, &root)?);
    let services = Services { host, store, root };
    if registry.get(IMAGE, None).is_some() {
        return Ok(registrations);
    }
    let live = services.clone();
    let definition = define_tool(DefineToolOptions {
        name: IMAGE.into(),
        description: "Generate or edit images when the user asks for image output. Select relevant references from the requested project files, session attachments or earlier tool results. Inspect local candidates with read_image and pass only the chosen images in referenceImages. Use existing attachmentIds directly. Omit references for independent text-to-image generation. For numbered annotations include the clean source and location guide, describe the changes and coordinates, and remove markers from the output. If a required reference is unavailable, ask instead of substituting an unrelated image or a text-only generation.".into(),
        parameters: image_parameters(),
        output_schema: json!({"type":"object","additionalProperties":true}),
        defer_loading: None,
        timeout_ms: Some(310_000.),
        is_concurrency_safe: Some(Arc::new(|_| false)),
        render: Arc::new(|_, value| {
            let attachment = serde_json::from_value(value["image"].clone())
                .map_err(|_| HarnessError::type_error("image"))?;
            Ok(vec![
                ContentBlock::Text {
                    text: image_caption(value),
                    extra: Default::default(),
                },
                ContentBlock::Image {
                    attachment,
                    offloaded: None,
                    extra: Default::default(),
                },
            ])
        }),
        presentation_meta: Some(Arc::new(|_, value| Ok(image_presentation(value)))),
        execute: Arc::new(move |args, exec| {
            let svc = live.clone();
            Box::pin(async move {
                let agent = exec
                    .agent
                    .as_ref()
                    .filter(|agent| serves(&svc.host, agent))
                    .ok_or_else(|| svc.failure(Fault::Denied))?;
                let signal = exec.signal();
                tokio::select! {
                    biased;
                    _ = signal.wait() => Err(HarnessError::abort("ABORTED", "ABORTED")),
                    result = svc.image(args, agent, &exec.call_id) => result,
                }
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    })
    .map_err(|e| e.to_string())?;
    let registration = registry
        .register(Arc::new(definition))
        .map_err(|e| e.to_string())?;
    let gate = services.host;
    let guard = registry.register_condition(IMAGE, move |agent| {
        let prefs = gate.tool_settings();
        serves(&gate, agent)
            && (prefs["imageGeneration"] == true || prefs["imageEditing"] == true)
    });
    registrations.push((registration, guard));
    Ok(registrations)
}
