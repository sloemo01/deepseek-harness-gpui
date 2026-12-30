//! Native inspection artifacts and window-local replay.

use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use gpui::{
    App, AsyncWindowContext, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, ScrollDelta, ScrollWheelEvent, Window, point, px, size,
};
use serde::Deserialize;

#[derive(Default)]
struct Inspection {
    snap: Option<PathBuf>,
    tree: Option<PathBuf>,
    frames: Option<PathBuf>,
    replay: Option<PathBuf>,
}

impl Inspection {
    fn from_env() -> Option<Self> {
        fn path(key: &str) -> Option<PathBuf> {
            std::env::var_os(key)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        }
        let options = Self {
            snap: path("DSH_NATIVE_SNAP"),
            tree: path("DSH_NATIVE_TREE"),
            frames: path("DSH_NATIVE_FRAME_DIR"),
            replay: path("DSH_NATIVE_REPLAY"),
        };
        (options.snap.is_some()
            || options.tree.is_some()
            || options.frames.is_some()
            || options.replay.is_some())
        .then_some(options)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Step {
    Wait(u64),
    Click([f32; 2]),
    Hover([f32; 2]),
    Scroll([f32; 3]),
    Drag([f32; 4]),
    /// Press at the first place, move over the others and let go at the last.
    Path(Vec<[f32; 2]>),
    /// The three parts of a drag, for one that needs a picture in between.
    Press([f32; 2]),
    Move([f32; 2]),
    Release([f32; 2]),
    /// Two fingers moving over the trackpad, in pixels.
    Pan([f32; 4]),
    Pinch([f32; 3]),
    Key(String),
    Type(String),
    Size([f32; 2]),
    Shot(String),
    /// A file dragged in from Finder, held at a position.
    FileOver(f32, f32, PathBuf),
    /// The dragged file let go at a position.
    FileDrop([f32; 2]),
}

pub(crate) fn install(window: AsyncWindowContext, report: fn() -> String, ready: fn() -> bool) {
    let Some(options) = Inspection::from_env() else {
        return;
    };
    window
        .spawn(async move |window| {
            if let Err(error) = run(window, options, report, ready).await {
                eprintln!("dsh-native inspection: {error:#}");
            }
        })
        .detach();
}

async fn run(
    window: &mut AsyncWindowContext,
    options: Inspection,
    report: fn() -> String,
    ready: fn() -> bool,
) -> gpui::Result<()> {
    let steps = match &options.replay {
        Some(path) => {
            let input = std::fs::File::open(path)
                .map_err(|error| path_error("open replay", path, error))?;
            serde_json::from_reader::<_, Vec<Step>>(input)
                .map_err(|error| path_error("parse replay", path, error))?
        }
        None => Vec::new(),
    };
    let deadline = Instant::now() + Duration::from_secs(120);
    // `DSH_REPLAY_AT_ONCE=1` starts with the window, to see a launch.
    let at_once = std::env::var_os("DSH_REPLAY_AT_ONCE").is_some_and(|value| value == "1");
    while !at_once && !ready() {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "backend was not ready within 120 seconds",
            )
            .into());
        }
        window
            .background_executor()
            .timer(Duration::from_millis(25))
            .await;
    }
    if let Some(dir) = &options.frames {
        std::fs::create_dir_all(dir)
            .map_err(|error| path_error("create frame directory", dir, error))?;
    }
    for (index, step) in steps.into_iter().enumerate() {
        let result = match step {
            Step::Wait(ms) => {
                window
                    .background_executor()
                    .timer(Duration::from_millis(ms))
                    .await;
                Ok(())
            }
            Step::Shot(name) => {
                if let Some(dir) = &options.frames {
                    frame(
                        window,
                        dir,
                        &format!("{:03}-{}", index + 1, shot_name(&name)?),
                    )
                } else {
                    Ok(())
                }
            }
            step => window.update(|window, cx| input(step, window, cx))?,
        };
        result.map_err(|error| error.context(format!("replay step {}", index + 1)))?;
    }
    if options.snap.is_some() {
        // The report shows the plugin runtime's last answer; ask it again so
        // the snapshot reflects registrations made during the replay.
        window.update(|_, _| {
            crate::app::plugin_bridge::unhosted_report();
        })?;
        window
            .background_executor()
            .timer(Duration::from_millis(500))
            .await;
    }
    window.update(|window, cx| -> gpui::Result<()> {
        if let Some(path) = &options.tree {
            let tree = window.inspect_element_tree(cx);
            std::fs::write(path, serde_json::to_vec(&tree)?)
                .map_err(|error| path_error("write tree", path, error))?;
        } else if options.snap.is_some() || options.frames.is_some() {
            window.draw(cx).clear();
        }
        if let Some(path) = &options.snap {
            std::fs::write(path, report())
                .map_err(|error| path_error("write snapshot", path, error))?;
        }
        if let Some(dir) = &options.frames {
            window.capture_frame_png(&dir.join("final.png"))?;
        }
        Ok(())
    })??;
    Ok(())
}

fn path_error(operation: &str, path: &Path, error: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("{operation} {}: {error}", path.display()))
}

fn shot_name(name: &str) -> gpui::Result<&str> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'-' | b'_'))
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid shot name").into());
    }
    Ok(name)
}

fn frame(window: &mut AsyncWindowContext, dir: &Path, name: &str) -> gpui::Result<()> {
    window.update(|window, cx| {
        window.draw(cx).clear();
        window.capture_frame_png(&dir.join(format!("{name}.png")))
    })?
}

fn scroll_presented() {
    crate::mark("scroll.presented");
}

fn input(step: Step, window: &mut Window, cx: &mut App) -> gpui::Result<()> {
    window.draw(cx).clear();
    let position = |x, y| point(px(x), px(y));
    let down = |x, y| {
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: position(x, y),
            click_count: 1,
            ..Default::default()
        })
    };
    let up = |x, y| {
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: position(x, y),
            click_count: 1,
            ..Default::default()
        })
    };
    match step {
        Step::Click([x, y]) => {
            window.dispatch_event(down(x, y), cx);
            crate::mark("replay.click");
            window.dispatch_event(up(x, y), cx);
        }
        Step::Hover([x, y]) => {
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: position(x, y),
                    ..Default::default()
                }),
                cx,
            );
        }
        Step::Scroll([x, y, lines]) => {
            crate::mark("replay.scroll");
            window.dispatch_event(
                PlatformInput::ScrollWheel(ScrollWheelEvent {
                    position: position(x, y),
                    delta: ScrollDelta::Lines(point(0.0, lines)),
                    wheel: true,
                    ..Default::default()
                }),
                cx,
            );
            window.observe_scene_presentation(scroll_presented);
        }
        Step::Drag([x, y, end_x, end_y]) => {
            window.dispatch_event(down(x, y), cx);
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: position(end_x, end_y),
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                }),
                cx,
            );
            window.dispatch_event(up(end_x, end_y), cx);
        }
        Step::Path(places) => {
            for (index, [x, y]) in places.iter().copied().enumerate() {
                let event = if index == 0 {
                    down(x, y)
                } else {
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position: position(x, y),
                        pressed_button: Some(MouseButton::Left),
                        ..Default::default()
                    })
                };
                window.dispatch_event(event, cx);
            }
            if let Some([x, y]) = places.last().copied() {
                window.dispatch_event(up(x, y), cx);
            }
        }
        Step::Press([x, y]) => {
            window.dispatch_event(down(x, y), cx);
        }
        Step::Move([x, y]) => {
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: position(x, y),
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                }),
                cx,
            );
        }
        Step::Release([x, y]) => {
            window.dispatch_event(up(x, y), cx);
        }
        Step::Pan([x, y, right, below]) => {
            window.dispatch_event(
                PlatformInput::ScrollWheel(ScrollWheelEvent {
                    position: position(x, y),
                    delta: ScrollDelta::Pixels(position(right, below)),
                    ..Default::default()
                }),
                cx,
            );
        }
        Step::Pinch([x, y, delta]) => {
            window.dispatch_event(
                PlatformInput::Pinch(gpui::PinchEvent {
                    position: position(x, y),
                    delta,
                    ..Default::default()
                }),
                cx,
            );
        }
        Step::Key(key) => {
            window.dispatch_keystroke(Keystroke::parse(&key)?, cx);
        }
        Step::Type(text) => {
            if !window.dispatch_text_input(&text, cx) {
                return Err(io::Error::other("no focused text input").into());
            }
        }
        Step::Size([width, height]) => {
            if width <= 0.0 || height <= 0.0 {
                return Err(
                    io::Error::new(io::ErrorKind::InvalidInput, "invalid window size").into(),
                );
            }
            window.resize(size(px(width), px(height)));
        }
        Step::FileOver(x, y, path) => {
            let position = position(x, y);
            let paths = gpui::ExternalPaths::new([path]);
            window.dispatch_event(
                PlatformInput::FileDrop(gpui::FileDropEvent::Entered { position, paths }),
                cx,
            );
        }
        Step::FileDrop([x, y]) => {
            let position = position(x, y);
            window.dispatch_event(
                PlatformInput::FileDrop(gpui::FileDropEvent::Submit { position }),
                cx,
            );
        }
        Step::Wait(_) | Step::Shot(_) => unreachable!(),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Step, shot_name};

    #[test]
    fn replay_uses_walk_scenario_json() {
        let steps = serde_json::from_str::<Vec<Step>>(include_str!(
            "../tools/scenarios/frozen-long-session.json"
        ))
        .unwrap();
        assert!(matches!(steps[0], Step::Wait(8000)));
        assert!(matches!(steps[1], Step::Click([118., 601.])));
        assert!(matches!(steps.last(), Some(Step::Shot(name)) if name == "long-session"));
        assert!(serde_json::from_str::<Vec<Step>>(r#"[{"click":[1,2],"key":"enter"}]"#).is_err());
        assert!(shot_name("../outside").is_err());
        for scenario in [
            include_str!("../tools/scenarios/compact-width.json"),
            include_str!("../tools/scenarios/link-hover.json"),
            include_str!("../tools/scenarios/reference.json"),
            include_str!("../tools/scenarios/settings-modal.json"),
            include_str!("../tools/scenarios/sidebar-grip.json"),
            include_str!("../tools/scenarios/terminal-content.json"),
        ] {
            serde_json::from_str::<Vec<Step>>(scenario).unwrap();
        }
    }
}
