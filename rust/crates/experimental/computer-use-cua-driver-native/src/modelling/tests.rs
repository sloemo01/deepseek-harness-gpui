use super::*;
use std::io::{BufRead as _, Write as _};
use std::sync::atomic::{AtomicU64, Ordering};

/// A folder whose path is short enough for a socket, removed at the end.
pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("dsh-bl-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        // As deep as the folder of the installed application, which is longer
        // than the path of a socket may be.
        let folder = std::env::temp_dir().join(name).join("Application Support/DeepSeek Harness GPUI/profile-web/web-backend");
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(self.0.ancestors().nth(4).unwrap());
    }
}

/// Stands in for Blender with the bridge: it repeats the code it is sent.
/// `quit` closes it, `forever` runs until it is told to stop.
pub(crate) fn stand_in(arguments: &[String]) -> i64 {
    let path = arguments.last().unwrap().clone();
    std::thread::spawn(move || {
        // The socket is gone once the test ends.
        while Path::new(&path).exists() {
            if let Ok(stream) = in_folder_of(Path::new(&path), |name| std::os::unix::net::UnixStream::connect(name))
                && !serve(stream)
            {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    std::process::id().into()
}

/// Whether the other end closed the line.
fn serve(mut stream: std::os::unix::net::UnixStream) -> bool {
    writeln!(stream, "{}", json!({ "pid": 1, "blender": "5.0.1" })).unwrap();
    let mut waits = None;
    for line in std::io::BufReader::new(stream.try_clone().unwrap()).lines() {
        let Ok(line) = line else { return true };
        let request: Value = serde_json::from_str(&line).unwrap();
        let mut answer = json!({ "id": request["id"], "pid": 1, "output": request["code"], "error": null, "scene": { "objects": [] } });
        if request["stop"] == true {
            let Some(id) = waits.take() else { continue };
            answer = json!({ "id": id, "error": "KeyboardInterrupt" });
        } else if request["code"] == "quit" {
            return false;
        } else if request["code"] == "forever" {
            waits = Some(request["id"].clone());
            continue;
        }
        if request["views"].as_array().is_some_and(|views| !views.is_empty()) {
            let picture = image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30]));
            picture.save_with_format(request["path"].as_str().unwrap(), image::ImageFormat::Png).unwrap();
            answer["picture"] = request["path"].clone();
        }
        writeln!(stream, "{answer}").unwrap();
    }
    true
}

fn code(code: &str) -> Request {
    Request::new(&json!({ "title": "test", "code": code, "views": [] })).unwrap()
}

async fn open(arguments: Vec<String>) -> Result<Option<i64>, String> {
    Ok(Some(stand_in(&arguments)))
}

async fn unopened(_: Vec<String>) -> Result<Option<i64>, String> {
    panic!("another Blender was opened")
}

#[tokio::test]
async fn a_chat_keeps_its_blender_until_that_closes() {
    let folder = Folder::new();
    let mut blender = Blender::new(&folder.0, "chat");
    let looked = Request::new(&json!({ "title": "test", "code": "print(1)" })).unwrap();
    let first = blender.ask(looked, open).await.unwrap();
    assert!(first.opened && first.text.contains("opened for this call") && first.text.contains("print(1)"), "{first:?}");
    assert!(first.picture.unwrap().starts_with(&[0xff, 0xd8]), "a JPEG");
    assert!(!blender.beside("png").exists());

    let second = blender.ask(code("print(2)"), unopened).await.unwrap();
    assert!(!second.opened && second.picture.is_none() && !second.text.contains("opened"), "{second:?}");

    let lost = blender.ask(code("quit"), unopened).await.unwrap_err();
    assert!(lost.contains("closed while it worked"), "{lost}");
    std::fs::remove_file(blender.beside("pid")).unwrap();
    assert!(blender.ask(code("print(3)"), open).await.unwrap().opened);
}

#[tokio::test]
async fn blender_finds_dsh_again_after_dsh_was_closed() {
    let folder = Folder::new();
    let mut before = Blender::new(&folder.0, "chat");
    before.ask(code("print(1)"), open).await.unwrap();
    drop(before);
    let mut after = Blender::new(&folder.0, "chat");
    let answer = after.ask(code("print(2)"), unopened).await.unwrap();
    assert!(!answer.opened && answer.text.contains("print(2)"), "{answer:?}");
}

#[tokio::test]
async fn a_call_that_ends_early_stops_its_code() {
    let folder = Folder::new();
    let mut blender = Blender::new(&folder.0, "chat");
    blender.ask(code("print(1)"), open).await.unwrap();
    let endless = tokio::time::timeout(Duration::from_millis(100), blender.ask(code("forever"), unopened));
    assert!(endless.await.is_err());
    let next = blender.ask(code("print(2)"), unopened).await.unwrap();
    assert!(next.text.contains("print(2)") && !next.text.contains("KeyboardInterrupt"), "{next:?}");
}

#[test]
fn a_request_that_cannot_work_is_refused() {
    let refused = |arguments: Value| Request::new(&arguments).err().unwrap();
    assert!(refused(json!({ "views": ["inside"] })).contains("unknown view"));
    assert!(refused(json!({ "views": ["top", "left", "right", "front", "back"] })).contains("at most"));
    assert!(refused(json!({ "file": "cup.blend" })).contains("full path"));
    assert!(refused(json!({ "around": [0, 0, 1] })).contains("four numbers"));
    assert!(refused(json!({ "around": [0, 0, 1, 0] })).contains("radius above 0"));
    assert!(refused(json!({ "file": "/tmp/cup.py" })).contains(".blend"));
}

const HEADLESS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/modelling/headless.py");

/// The installed Blender without a window and with settings of its own, which
/// ends with the test.
struct Real {
    folder: Folder,
    child: Option<std::process::Child>,
}

impl Real {
    fn new() -> Self {
        let folder = Folder::new();
        std::fs::create_dir_all(folder.0.join("home")).unwrap();
        Self { folder, child: None }
    }

    async fn open(&mut self, arguments: Vec<String>) -> Result<Option<i64>, String> {
        let home = self.folder.0.join("home");
        let child = std::process::Command::new("/Applications/Blender.app/Contents/MacOS/Blender")
            .args(["--background", "--factory-startup", "--offline-mode", "--python", HEADLESS, "--"])
            .args(arguments.into_iter().skip(1))
            .env("HOME", &home)
            .env("BLENDER_USER_RESOURCES", &home)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        Ok(Some(i64::from(self.child.insert(child).id())))
    }
}

impl Drop for Real {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Needs Blender on this Mac: `cargo test … -- --ignored real_blender`.
#[tokio::test]
#[ignore = "starts the installed Blender, without a window"]
async fn the_real_blender_builds_checks_and_pictures_a_model() {
    let mut real = Real::new();
    let folder = real.folder.0.clone();
    let mut blender = Blender::new(&folder, "chat");
    let build = "
for item in list(bpy.data.objects): bpy.data.objects.remove(item)
bpy.ops.mesh.primitive_cylinder_add(radius=.5, depth=1)
bpy.context.object.name = 'Cup'
bpy.ops.object.mode_set(mode='EDIT')
mesh = bmesh.from_edit_mesh(bpy.context.object.data)
bmesh.ops.delete(mesh, geom=[f for f in mesh.faces if f.normal.z > .9], context='FACES_ONLY')
bmesh.update_edit_mesh(bpy.context.object.data)
print('built')
";
    let all = json!({ "title": "Cup", "code": build, "views": ["front", "top", "perspective"] });
    let built = blender.ask(Request::new(&all).unwrap(), |arguments| real.open(arguments)).await.unwrap();
    assert!(built.opened && built.text.contains("built") && built.text.contains("\"open_edges\":32"), "{}", built.text);
    assert!(built.text.contains("\"mode\":\"EDIT\"") && built.text.contains("\"size\":[1.0,1.0,1.0]"), "{}", built.text);
    let sheet = image::load_from_memory(&built.picture.unwrap()).unwrap();
    assert_eq!((sheet.width(), sheet.height()), (1284, 1284));

    let failed = blender.ask(code("x = 1\nbpy.data.objects['No'].name"), unopened).await.unwrap();
    assert!(failed.text.contains("line 2") && failed.text.contains("KeyError"), "{}", failed.text);
    let endless = tokio::time::timeout(Duration::from_millis(400), blender.ask(code("while True: pass"), unopened));
    assert!(endless.await.is_err());
    let free = blender.ask(code("left = [*bpy.data.scenes, *bpy.data.cameras, *bpy.data.worlds, *bpy.data.lights]\nprint('left', [one.name for one in left if one.name.startswith('DSH') and one.name != 'DSH test'])"), unopened).await.unwrap();
    assert!(free.text.contains("left []"), "the pictures leave nothing behind: {}", free.text);

    let file = folder.join("cup.blend");
    let other = Request::new(&json!({ "title": "open", "file": file, "views": [] })).unwrap();
    let kept = blender.ask(other, unopened).await.unwrap();
    assert!(kept.text.contains("not saved"), "{}", kept.text);
    blender.ask(code(&format!("bpy.ops.wm.save_as_mainfile(filepath={file:?})")), unopened).await.unwrap();
    let other = Request::new(&json!({ "title": "open", "file": file, "focus": ["Cup", "Lid"] })).unwrap();
    let opened = blender.ask(other, unopened).await.unwrap();
    assert!(opened.text.contains("cup.blend") && opened.text.contains("[\"Lid\"]"), "{}", opened.text);

    // DSH was closed and opened again.
    drop(blender);
    let mut blender = Blender::new(&folder, "chat");
    assert!(!blender.ask(code("print(1)"), unopened).await.unwrap().opened);
}

#[tokio::test]
#[ignore = "starts the installed Blender, without a window"]
async fn the_real_blender_sculpts_on_both_sides_with_pressure() {
    let mut real = Real::new();
    let mut blender = Blender::new(&real.folder.0.clone(), "chat");
    let sculpt = "
for item in list(bpy.data.objects): bpy.data.objects.remove(item)
def places(item):
    found = np.empty(len(item.data.vertices) * 3, np.float32)
    item.data.vertices.foreach_get('co', found)
    return found.reshape(-1, 3)
def ball(): return organic('Ball', [dict(at=(0, 0, 0), size=(.08, .09, .1))], detail=.002)
item = ball()
mesh = bmesh.new(); mesh.from_mesh(item.data)
print('closed', all(edge.is_manifold for edge in mesh.edges), 'volume', round(mesh.calc_volume(signed=True) * 1e6))
def height(kind, points, **more):
    item = ball(); before = places(item)
    brush(kind, points, size=.014, strength=.2, item=item, **more)
    bpy.ops.object.mode_set(mode='OBJECT')
    out = ((places(item) - before) * before / np.linalg.norm(before, axis=1)[:, None]).sum(axis=1) * 1000
    right, left = out[before[:, 0] > .001], out[before[:, 0] < -.001]
    return round(float(right[np.abs(right).argmax()]), 1), round(float(left[np.abs(left).argmax()]), 1)
line = [(.05, -.05, .07), (.04, -.06, .06)]
raised, carved, one, light = height('Draw', line), height('Draw', line, invert=True), height('Draw', line, mirror=False), height('Draw', line, pressure=.3)
print('raised', raised[0] > 1 and raised[0] == raised[1], 'carved', carved[0] < -1, 'one side', one[1] == 0, 'light', 0 < light[0] < raised[0] / 2)
pulled = height('Grab', [(.08, 0, 0), (.1, 0, 0)])
print('pulled', pulled[0] > 2)
settings = bpy.context.tool_settings.sculpt.brush
print('kept', bpy.context.mode, round(settings.strength, 2))
organic('Ball', [dict(shape='tube', through=[(0, 0, 0), (.05, 0, .02), (.1, 0, 0)], size=[.01, .02, .01]), dict(at=(.05, 0, .02), size=.01, cut=True)], detail=.002)
print('one object', len(bpy.data.objects), sum(mesh.name.startswith('Ball') for mesh in bpy.data.meshes))
try: brush('Chisel', [(0, 0, 0)], size=.01)
except ValueError as error: print(error)
try: brush('Comb', [(0, 0, 0)], size=.01, use='hair')
except ValueError as error: print(error)
item = ball()
item.data.color_attributes.active_color = item.data.color_attributes.new('Paint', 'FLOAT_COLOR', 'POINT')
brush('Paint Hard', [(0, -.09, 0), (.03, -.08, .02)], size=.02, strength=1, use='vertex', color=(1, 0, 0), mirror=False)
paint = np.empty(len(item.data.vertices) * 4, np.float32)
item.data.color_attributes['Paint'].data.foreach_get('color', paint)
print('painted', 50 < (paint.reshape(-1, 4)[:, 1] < .5).sum() < 2000)
bpy.ops.object.mode_set(mode='OBJECT')
try: organic('Ball', [dict(at=(0, 0, 0), size=1)], detail=.0001)
except ValueError as error: print(error)
";
    let asked = json!({ "title": "Ball", "code": sculpt, "views": ["front"], "around": [0.05, 0, 0.02, 0.05] });
    let text = blender.ask(Request::new(&asked).unwrap(), |arguments| real.open(arguments)).await.unwrap().text;
    for expected in [
        "closed True volume 301",
        "raised True carved True one side True light True",
        "pulled True",
        "kept OBJECT",
        "one object 1 1",
        "no brush 'Chisel' for sculpt, only Airbrush, ",
        "painted True",
        "takes no strokes from code",
        "too fine for this size; use 0.",
    ] {
        assert!(text.contains(expected), "{expected} is missing in: {text}");
    }
}

/// The code an agent is given to start a finished head from.
#[tokio::test]
#[ignore = "starts the installed Blender, without a window"]
async fn the_real_blender_runs_the_guide_to_faces() {
    let form = include_str!("../../../../../apps/web/assets/skills/computer-use/references/blender-people.md");
    let skin = include_str!("../../../../../apps/web/assets/skills/computer-use/references/blender-skin.md");
    let mut real = Real::new();
    let mut blender = Blender::new(&real.folder.0.clone(), "chat");
    blender.ask(code("for item in list(bpy.data.objects): bpy.data.objects.remove(item)"), |arguments| real.open(arguments)).await.unwrap();
    let blocks = |guide: &'static str| -> Vec<&str> {
        guide.split("```python\n").skip(1).map(|rest| rest.split("```").next().unwrap()).collect()
    };
    let (mut form, skin) = (blocks(form), blocks(skin));
    assert_eq!((form.len(), skin.len()), (3, 4));
    // The skin and the eyes come before the hair.
    form.splice(2..2, skin);
    let mut text = String::new();
    for block in form {
        text = blender.ask(code(block), unopened).await.unwrap().text;
        assert!(!text.contains("Traceback") && !text.contains("Error"), "{text}");
    }
    for name in ["Head", "Hair", "Brows", "Lashes", "Eye left", "Eye right"] {
        assert!(text.contains(&format!("\"name\":\"{name}\"")), "{name} is missing in: {text}");
    }
    let skin = "
item = bpy.data.objects['Head']
print('quads', all(len(face.vertices) == 4 for face in item.data.polygons), 20000 < len(item.data.polygons) < 30000)
for kind in ('color', 'roughness', 'bump', 'normal'):
    image = skin_map(item, kind)
    pixels = np.empty(len(image.pixels), np.float32)
    image.pixels.foreach_get(pixels)
    print(kind, tuple(image.size), bool(pixels.reshape(-1, 4)[:, :3].std() > .01))
";
    let text = blender.ask(code(skin), unopened).await.unwrap().text;
    for expected in ["quads True True", "color (2048, 2048) True", "roughness (2048, 2048) True", "bump (2048, 2048) True", "normal (2048, 2048) True"] {
        assert!(text.contains(expected), "{expected} is missing in: {text}");
    }

    // A painted map is part of the saved file.
    let file = real.folder.0.join("head.blend");
    blender.ask(code(&format!("bpy.ops.wm.save_as_mainfile(filepath={file:?})")), unopened).await.unwrap();
    let again = json!({
        "title": "open", "file": file, "views": [],
        "code": "print([(image.name, image.size[0]) for image in bpy.data.images if image.name.startswith('Head')])",
    });
    let text = blender.ask(Request::new(&again).unwrap(), unopened).await.unwrap().text;
    let maps = "[('Head bump', 2048), ('Head color', 2048), ('Head normal', 2048), ('Head roughness', 2048)]";
    assert!(text.contains(maps), "{text}");
}
