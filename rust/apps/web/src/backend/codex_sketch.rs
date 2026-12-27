//! The tool an agent draws with (sketch-agent-tool.js, sketch-command-schema.js).
//! The board itself is `dsh_experimental_codex_sketch`; the window shows the
//! same one.
use super::*;
use dsh_experimental_codex_sketch::{Board, Boards, CHECKPOINT, IDLE};

const NAME: &str = "codex_sketch";
/// A reference goes to the board as a data URL of at most 2 MB.
const MAX_REFERENCE: usize = 1_400_000;
const MAX_PICTURE: usize = 6 * 1024 * 1024;
const DESCRIPTION: &str = "Edit the sketch board in this session using native editable strokes and layers. Use for @sketch requests and explicit follow-up edits to that drawing. The toolbar pen button is for manual drawing; do not require the user to open it. Start with inspect for the runId, documentId, revision and command reference. Draw with the svg op whenever possible: one SVG document per stage (paths, shapes, groups, transforms; see the reference from inspect) is far faster and richer than hand-placed strokes, and still becomes native editable strokes. Draw with depth, not flat colour: skies, skin, metal and glass take real linear/radial gradients (fill=\"url(#id)\"), glows, shadows, haze and distant things take a feGaussianBlur filter (soft edge), and light comes from a consistent direction with a darker shade, a lighter highlight and a reflected-light edge on each form. Draw the shapes, hair, clothing and lettering outlines of every layer with svg; use stroke commands only for small corrections and native text. Apply atomic batches and preview between stages. When drawing from a reference, choose the relevant image from this session (including an earlier generated image) and call reference with its attachmentId once after inspect to put it on the board as a hidden picture layer. To reproduce a reference faithfully, draw it yourself in stages, from big to small: 1) write a short plan (parts, drawing order, rough position and size of each), using preview with grid and measure with palette and regions to read proportions, key positions and the main colours, and measure scan along a few rows and columns to find exact edges; 2) block in the silhouette and the big colour areas (hair, clothes, skin, background) as filled shapes; 3) after every apply read progress (error, previous error, worst cells) and use preview mode side or diff, with box to zoom into a part, to see what is off; 4) fix the worst area first (position and size before colour, colour before detail), 5) then shading, then outlines and small details (eyes, headphones, patterns). Read exact colours from the reference with measure points instead of guessing. If a stage raised the error or looks wrong, undo it instead of painting over it. When the whole picture is roughly right, do refinement passes region by region instead of stopping: split the picture into its parts (for a figure: head and face, each mass of hair, torso, each arm, each leg, shoes and small accessories). For every part, call preview mode side with box set to that part and grid on (zoomed up to 3x) and look at reference and drawing next to each other, then measure with box on the same part and use scan along an edge to read exact positions; list the three biggest differences (edge position, size, colour, missing detail), fix them with targeted object updates or a replacement shape, and check progress. A part is done when its error stops falling or the zoomed pair looks the same; then go to the next part. Make at least one pass over every part before you finish, and never end with the first full draft. Stop when every part has had its pass and the error stops improving. When a reference picture is on the board, keep its layer hidden while drawing (compare shows it anyway), measure its key positions with preview grid, draw big shapes first, and after each stage check preview compare and fix the largest offset before adding detail. For repeated details such as hair strands or lace, generate the SVG with a script instead of placing each one by hand. and call finish to save the finished draft and release the editing lock. save is only a checkpoint. Closing the board does not stop drawing. If the user stops drawing, do not retry. Never generates AI images or sends messages. Finish returns the saved drawing as a native image attachment displayed by DSH. Refer to that attachment; never invent a Markdown image URL or use a shell-output/log path as an image. Inspect starts the board for this session. If this session is in view, its board opens automatically. Drawing continues in the background when the user switches sessions, and other sessions can draw independently. On timeout inspect before retrying; reuse the exact requestId only for the same request.";

fn object(properties: Value) -> Value {
    json!({"type":"object","additionalProperties":false,"properties":properties})
}
/// A value with `required`, as `define_tool` reads it.
fn needed(mut schema: Value) -> Value {
    schema["required"] = json!(true);
    schema
}
fn numbers(names: &[&str], required: bool) -> Value {
    let number = || if required { needed(json!({"type":"number"})) } else { json!({"type":"number"}) };
    object(names.iter().map(|name| ((*name).to_owned(), number())).collect::<serde_json::Map<_, _>>().into())
}
fn merged(mut base: Value, more: Value) -> Value {
    if let (Value::Object(base), Value::Object(more)) = (&mut base, more) {
        base.extend(more);
    }
    base
}
fn commands() -> Value {
    let point = || numbers(&["x", "y"], true);
    let points = || json!({"type":"array","items":point()});
    let stop = object(json!({
        "offset":{"type":"number","required":true}, "color":{"type":"string","required":true}, "opacity":{"type":"number"},
    }));
    let place = numbers(&["x1", "y1", "x2", "y2", "cx", "cy", "r", "ry", "fx", "fy"], false);
    let gradient = object(merged(
        place["properties"].clone(),
        json!({
            "type":{"type":"string","required":true,"enum":["linear","radial","none"]},
            "stops":{"type":"array","items":stop},
        }),
    ));
    let clip = object(json!({
        "shape":{"type":"string","required":true,"enum":["polygon","bezier","rectangle","circle","none"]},
        "points":points(),
    }));
    let style = json!({
        "color":{"type":"string"}, "width":{"type":"number"}, "opacity":{"type":"number"}, "fill":{"type":"boolean"},
        "text":{"type":"string"}, "points":points(), "gradient":gradient, "blur":{"type":"number"},
        "blend":{"type":"string"}, "clip":clip,
    });
    let segment = object(json!({"control1":needed(point()),"control2":needed(point()),"end":needed(point())}));
    let command = merged(
        json!({
            "op":{"type":"string","required":true,"enum":["stroke","object","layer","resize","svg"]},
            "id":{"oneOf":[{"type":"string"},{"type":"integer"}],"description":"Object string ID. Layer add: optional NEW unique integer ID; other layer actions: existing layer ID."},
            "after":{"type":"integer","description":"Layer add only: existing layer to insert after; defaults to active."},
            "start":point(), "segments":{"type":"array","items":segment}, "layer":{"type":"integer"},
            "shape":{"type":"string","enum":["pen","line","arrow","text","rectangle","circle","ellipse","polygon","bezier","eraser","triangle","diamond","star"]},
            "action":{"type":"string","enum":["update","duplicate","delete","add","select","rename","visible","up","down","clear","blend"]},
            "svg":{"type":"string","description":"op svg only: a complete <svg viewBox=\"0 0 W H\"> document (W and H equal to the canvas width and height from inspect). Imported as native editable strokes; the fastest way to draw a whole scene. Optional layer sets the target layer."},
            "value":{"type":"string"}, "ratio":{"type":"string","enum":["1:1","4:3","3:4","16:9","9:16"]},
            "patch":object(style.clone()), "transform":numbers(&["dx", "dy", "scaleX", "scaleY"], false),
        }),
        style,
    );
    json!({"type":"array","items":object(command)})
}
fn parameters() -> Value {
    let described = |mut schema: Value, text: &str| {
        schema["description"] = json!(text);
        schema
    };
    let part = numbers(&["x", "y", "width", "height"], true);
    let scan = numbers(&["x1", "y1", "x2", "y2"], true);
    json!({
        "action":{"type":"string","required":true,"enum":["inspect","apply","undo","reference","preview","measure","save","finish"]},
        "runId":{"type":"string","description":"From inspect; required for all other actions. Never reuse a stopped run."},
        "documentId":{"type":"string","description":"From inspect; required except for inspect."},
        "revision":{"type":"integer","description":"From latest response; required for apply/reference/save/finish."},
        "requestId":{"type":"string","description":"Unique id for apply/reference/save/finish; exact retries are deduplicated. After timeout inspect recentRequests before repeating a write."},
        "commands":{"oneOf":[commands(),{"type":"string"}],"description":"Prefer a native command array. Legacy JSON string also accepted. Required for apply. Use named objects and update existing IDs; prefer Bezier start + segments (control1/control2/end) for curves, not hundreds of pen points."},
        "name":{"type":"string","description":"Draft name for save/finish."},
        "attachmentId":{"type":"string","description":"reference only: the attachmentId of the chosen session image or image tool result (copy it from the image block, never a path or filename). It is added to the board as a hidden picture layer, ready for preview compare."},
        "compare":{"type":"boolean","description":"preview only: blend the drawing 50/50 with the reference picture layer on the board, so offsets show as ghosting. Needs a picture layer; if missing, load the intended session image with reference first."},
        "grid":{"type":"boolean","description":"preview only: overlay a labelled grid every 100 canvas pixels, to read positions and sizes instead of guessing them."},
        "mode":{"type":"string","enum":["side","diff"],"description":"preview only: side = reference and your drawing next to each other; diff = reference, drawing and a difference heat map."},
        "box":described(part, "preview and measure: only this part of the canvas, normalised 0..1 (zoomed in for preview)."),
        "regions":{"type":"integer","description":"measure only: where each of this many (1–12) main colours of the reference sits: share, centre and box."},
        "scan":described(scan, "measure only: a line (0..1 coordinates); returns the colour runs of the reference and of your drawing along it, with exact positions."),
        "palette":{"type":"integer","description":"measure only: also return this many (1–12) main colours of the reference with their share of the area."},
        "cells":{"type":"boolean","description":"measure only: return every cell of the columns x rows grid (error, reference and drawing colour, tone = lighter or darker than the reference) instead of the worst ten."},
        "look":{"type":"boolean","description":"apply only: also return the reference and your drawing side by side after this batch."},
        "steps":{"type":"integer","description":"undo only: how many applied batches to take back, 1–20, default 1."},
        "columns":{"type":"integer","description":"measure only: grid columns, 1–16, default 6."},
        "rows":{"type":"integer","description":"measure only: grid rows, 1–16, default 8."},
        "points":{"type":"array","description":"measure only: up to 40 {x,y} points (0..1) whose reference and drawing colours are returned.","items":numbers(&["x", "y"], true)},
        "offset":{"type":"integer","description":"inspect only: object list offset, default 0. Follow nextOffset for further pages."},
        "objectId":{"type":"string","description":"inspect only: return full editable geometry for this object, in layer (defaults to active layer)."},
        "layer":{"type":"integer","description":"inspect only: layer containing objectId."},
    })
}

fn enabled(host: &Subscription) -> bool {
    let prefs = host.tool_settings();
    ["imageSketchAgent", "imageSketch", "imageEditing"].iter().all(|name| prefs[name] == true)
}
fn refused(message: impl Into<String>) -> HarnessError {
    HarnessError::named("SketchError", message, "SKETCH_FAILED")
}

/// The picture a `reference` call names, as the board takes it.
async fn reference(
    request: &mut Value,
    messages: &[Value],
    store: &Arc<dyn AttachmentStore>,
) -> Result<(), HarnessError> {
    let wanted = json!([{"attachmentId":request["attachmentId"]}]);
    let found = images::references(&wanted, messages).map_err(|failure| {
        refused(match failure.fault {
            Fault::Denied => "The selected image attachment cannot be found in the current session. Copy attachmentId from an image block or image tool result in this session; never pass a path or filename.".into(),
            _ => failure.message.unwrap_or_else(|| "attachmentId is required".into()),
        })
    })?;
    let found = serde_json::from_value(found[0].clone()).map_err(|_| refused("The image reference is invalid"))?;
    let image = store
        .read_image(&found)
        .await
        .map_err(|error| refused(format!("The reference image could not be read: {error}")))?;
    if image.data.len() > MAX_REFERENCE {
        return Err(refused("The reference image is too large to send to the board; ask the user to add it with the pictures button on the board"));
    }
    request["image"] = images::encode(image.reference.media_type.as_str(), &image.data)["image_url"].take();
    request["name"] = json!(image.reference.name.as_deref().unwrap_or("reference"));
    Ok(())
}

/// Keeps what an agent drew, and ends its run when no call follows.
fn follow(board: &Arc<Board>) {
    let revision = board.watch().borrow().revision;
    let kept = board.clone();
    tokio::spawn(async move {
        tokio::time::sleep(CHECKPOINT).await;
        let done = tokio::task::spawn_blocking(move || kept.checkpoint(revision)).await;
        if let Ok(Err(error)) = done {
            tracing::warn!("codex-subscription: sketch checkpoint failed: {error}");
        }
    });
    let board = Arc::downgrade(board);
    tokio::spawn(async move {
        tokio::time::sleep(IDLE).await;
        if let Some(board) = board.upgrade() {
            board.expire(IDLE);
        }
    });
}

/// One call on the board of `session`. `messages` are read only for a call that
/// names a picture of the chat.
async fn draw(
    boards: &'static Boards,
    store: &Arc<dyn AttachmentStore>,
    mut request: Value,
    session: String,
    untitled: String,
    messages: impl FnOnce() -> Result<Vec<Value>, HarnessError>,
) -> Result<Value, HarnessError> {
    let action = request["action"].as_str().unwrap_or_default().to_owned();
    if action == "apply" {
        if let Some(text) = request["commands"].as_str() {
            request["commands"] = serde_json::from_str(text).unwrap_or_default();
        }
        if !request["commands"].is_array() {
            return Err(refused("commands must be a native array or JSON array string"));
        }
    }
    if action == "reference" {
        reference(&mut request, &messages()?, store).await?;
    }
    if let Some(fields) = request.as_object_mut() {
        fields.remove("attachmentId");
    }
    // A caller that gives up does not stop the board, so the board is followed
    // by the task that changes it.
    let work = tokio::spawn(async move {
        let work = tokio::task::spawn_blocking(move || {
            let board = boards.get(&session);
            let reply = board.execute(&request, &untitled);
            (board, reply)
        });
        let (board, reply) = work.await?;
        follow(&board);
        Ok::<_, tokio::task::JoinError>(reply)
    });
    let reply = work
        .await
        .and_then(|reply| reply)
        .map_err(|_| refused("The sketch board stopped; inspect again"))?
        .map_err(|error| refused(error.message))?;
    let mut value = reply.value;
    let Some(png) = reply.png else { return Ok(value) };
    if png.len() > MAX_PICTURE {
        return Err(refused("Invalid sketch preview"));
    }
    let finished = action == "finish";
    let name = if finished { "sketch-finished.png" } else { "sketch-preview.png" };
    let image = store
        .save_image(SaveImageAttachment { data: png.into(), name: Some(name.into()), media_type: ImageMediaType::Png })
        .await
        .map_err(|error| refused(format!("The drawing could not be added to this chat: {error}")))?;
    value["image"] = json!(image);
    if finished {
        value["delivery"]["image"] = json!(image);
        value["delivery"]["note"] = json!("The saved drawing is attached and displayed by DSH. Refer to the attached image directly; never use a shell-output/log path as an image.");
    }
    Ok(value)
}

pub(super) fn register(
    registry: &ToolRegistry,
    host: &Arc<Subscription>,
    store: &Arc<dyn AttachmentStore>,
    root: &Path,
) -> Result<Bindings, String> {
    if registry.get(NAME, None).is_some() {
        return Ok(Vec::new());
    }
    let boards = dsh_experimental_codex_sketch::start(root.join("codex-sketches-v1"));
    let (live, store) = (host.clone(), store.clone());
    let definition = define_tool(DefineToolOptions {
        name: NAME.into(),
        description: DESCRIPTION.into(),
        parameters: parameters(),
        output_schema: json!({"type":"object","additionalProperties":true}),
        defer_loading: None,
        timeout_ms: Some(25_000.),
        is_concurrency_safe: Some(Arc::new(|_| false)),
        render: Arc::new(|_, value| {
            let mut text = value.clone();
            let image = text.as_object_mut().and_then(|fields| fields.remove("image"));
            let mut blocks = vec![ContentBlock::Text { text: text.to_string(), extra: Default::default() }];
            if let Some(image) = image {
                blocks.push(ContentBlock::Image {
                    attachment: serde_json::from_value(image).map_err(|_| HarnessError::type_error("image"))?,
                    offloaded: None,
                    extra: Default::default(),
                });
            }
            Ok(blocks)
        }),
        presentation_meta: Some(Arc::new(|args, value| {
            let finished = args["action"] == "finish" && value["image"].is_object();
            let kind = if finished { "codex-subscription-sketch-finish" } else { "codex-subscription-sketch" };
            Ok(json!({"kind":kind,"documentId":value["documentId"],"revision":value["revision"]}))
        })),
        execute: Arc::new(move |args, exec| {
            let (host, store) = (live.clone(), store.clone());
            Box::pin(async move {
                let agent = exec.agent.as_ref().ok_or_else(|| refused("A session-owned sketch call is required"))?;
                if !enabled(&host) {
                    return Err(refused("Sketch is disabled"));
                }
                let untitled = format!(
                    "{} {}",
                    host.tool_message("sketchTitle"),
                    chrono::Local::now().format("%Y-%m-%d %H:%M")
                );
                let messages = || {
                    agent.session().derive_messages().map_err(|_| refused("The session could not be read"))
                };
                let signal = exec.signal();
                tokio::select! {
                    biased;
                    _ = signal.wait() => Err(HarnessError::abort("ABORTED", "ABORTED")),
                    result = draw(boards, &store, args, agent.id().as_str().to_owned(), untitled, messages) => result,
                }
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    })
    .map_err(|e| e.to_string())?;
    let registration = registry.register(Arc::new(definition)).map_err(|e| e.to_string())?;
    let gate = host.clone();
    let guard = registry.register_condition(NAME, move |_| enabled(&gate));
    Ok(vec![(registration, guard)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_attachment_attachment_local::units::u009b::canonical_store::LocalAttachmentStore;

    #[tokio::test]
    async fn an_agent_draws_compares_and_finishes_on_the_board_of_its_chat() {
        let home = tempfile::tempdir().unwrap();
        let boards: &Boards = Box::leak(Box::new(Boards::new(home.path().join("sketches"))));
        let store: Arc<dyn AttachmentStore> = Arc::new(LocalAttachmentStore::open(home.path()));
        let call = |request: Value, messages: Vec<Value>| {
            let store = store.clone();
            async move { draw(boards, &store, request, "chat".into(), "Untitled".into(), || Ok(messages)).await }
        };
        let seen = call(json!({"action":"inspect"}), Vec::new()).await.unwrap();
        let on = |action: &str, revision: &Value, more: Value| {
            merged(
                json!({"action":action,"runId":seen["runId"],"documentId":seen["documentId"],
                    "revision":revision,"requestId":action}),
                more,
            )
        };
        let wrong = call(on("apply", &seen["revision"], json!({"commands":"{}"})), Vec::new()).await;
        assert_eq!(wrong.unwrap_err().message, "commands must be a native array or JSON array string");
        // A list written as text works like a native one.
        let drawing = r##"[{"op":"stroke","id":"sun","shape":"circle","color":"#ffcc00","fill":true,"points":[{"x":0.1,"y":0.1},{"x":0.4,"y":0.4}]}]"##;
        let drawn = call(on("apply", &seen["revision"], json!({"commands":drawing})), Vec::new()).await.unwrap();

        let preview = call(on("preview", &Value::Null, json!({})), Vec::new()).await.unwrap();
        assert_eq!(preview["image"]["name"], "sketch-preview.png");
        let id = preview["image"]["attachmentId"].clone();
        let shown = vec![json!({"role":"tool","content":[{"type":"image","attachment":preview["image"]}]})];
        let unknown = call(on("reference", &drawn["revision"], json!({"attachmentId":format!("sha256:{}", "0".repeat(64))})), shown.clone()).await;
        assert!(unknown.unwrap_err().message.contains("cannot be found in the current session"));
        let added = call(on("reference", &drawn["revision"], json!({"attachmentId":id})), shown).await.unwrap();
        assert_ne!(added["revision"], drawn["revision"]);

        let done = call(on("finish", &added["revision"], json!({"name":"Sun"})), Vec::new()).await.unwrap();
        assert_eq!(done["image"]["name"], "sketch-finished.png");
        assert_eq!(done["delivery"]["image"], done["image"]);
        assert!(done["delivery"]["note"].as_str().unwrap().contains("displayed by DSH"));
    }

    #[tokio::test]
    async fn a_change_is_kept_when_nobody_waits_for_it() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("sketches");
        let boards: &Boards = Box::leak(Box::new(Boards::new(folder.clone())));
        let store: Arc<dyn AttachmentStore> = Arc::new(LocalAttachmentStore::open(home.path()));
        let call = |request: Value| draw(boards, &store, request, "left".into(), String::new(), || Ok(Vec::new()));
        let seen = call(json!({"action":"inspect"})).await.unwrap();
        let line = json!([{"op":"stroke","shape":"line","color":"#000000","points":[{"x":0,"y":0},{"x":1,"y":1}]}]);
        let mut left = Box::pin(call(json!({"action":"apply","runId":seen["runId"],"documentId":seen["documentId"],
            "revision":seen["revision"],"requestId":"a","commands":line})));
        assert!(futures::poll!(left.as_mut()).is_pending());
        drop(left);
        tokio::time::sleep(CHECKPOINT * 2).await;
        // A restart finds it.
        assert!(Boards::new(folder).get("left").watch().borrow().recovered);
    }

    #[test]
    fn real_calls_pass_the_schema_and_wrong_ones_do_not() {
        let spec = parameters();
        let problems = |args: Value| dsh_core_tools::units::u022b::validate_args(&spec, &args).unwrap();
        let at = |x: f64, y: f64| json!({"x":x,"y":y});
        let apply = |commands: Value| json!({"action":"apply","runId":"run-1","documentId":"d","revision":0,"requestId":"a","commands":commands});
        for good in [
            json!({"action":"inspect"}),
            apply(json!("[]")),
            apply(json!([
                {"op":"stroke","id":"sun","shape":"circle","color":"#ffcc00","fill":true,"points":[at(0.1, 0.1), at(0.4, 0.4)],
                 "gradient":{"type":"linear","x1":0,"y1":0,"x2":1,"y2":1,"stops":[{"offset":0,"color":"#ffffff"},{"offset":1,"color":"#000000","opacity":0.5}]},
                 "clip":{"shape":"circle","points":[at(0., 0.), at(1., 1.)]}},
                {"op":"stroke","shape":"bezier","color":"#123456","start":at(0., 0.),
                 "segments":[{"control1":at(0.2, 0.),"control2":at(0.8, 1.),"end":at(1., 1.)}]},
                {"op":"layer","action":"add","id":4,"after":1,"value":"Sky"},
                {"op":"object","action":"update","id":"sun","patch":{"color":"#ff0000"},"transform":{"dx":0.1}},
                {"op":"resize","ratio":"16:9"},
            ])),
            json!({"action":"measure","runId":"r","documentId":"d","box":{"x":0,"y":0,"width":0.5,"height":0.5},
                "scan":{"x1":0,"y1":0,"x2":1,"y2":1},"points":[at(0.5, 0.5)],"regions":3}),
        ] {
            assert_eq!(problems(good), Vec::<String>::new());
        }
        for bad in [
            json!({}),
            json!({"action":"paint"}),
            apply(json!([{"shape":"circle"}])),
            apply(json!([{"op":"stroke","points":[{"x":0.1}]}])),
            json!({"action":"measure","scan":{"x1":0}}),
        ] {
            assert!(!problems(bad.clone()).is_empty(), "{bad}");
        }
    }
}
