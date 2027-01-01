"""Runs inside Blender, which DSH starts with this file.

It connects to DSH at the Unix socket named after `--dsh-socket`. DSH listens
there, and not Blender, because another program could send its own code to a
socket of Blender's. DSH sends one JSON request per line: Python code to run, and
the views to take a picture from. Each gets one JSON line as its answer. The code
runs on Blender's main thread, where `bpy` may be used.
"""

import contextlib
import ctypes
import ctypes.util
import io
import json
import math
import os
import queue
import socket
import sys
import threading
import time
import traceback

import bmesh
import bpy
import mathutils
import numpy

OUTPUT_LIMIT = 12000
LISTED_OBJECTS = 60
CHECKED_VERTICES = 200000
SOLID = ("MESH", "CURVE", "SURFACE", "META", "FONT", "CURVES", "POINTCLOUD", "VOLUME", "GREASEPENCIL")
# Where a view looks from. Blender's front is -Y.
VIEWS = {
    "front": (0, -1, 0),
    "back": (0, 1, 0),
    "right": (1, 0, 0),
    "left": (-1, 0, 0),
    "top": (0, 0, 1),
    "bottom": (0, 0, -1),
    "perspective": (0.75, -1, 0.55),
    "back_perspective": (-0.75, 1, 0.55),
}

requests = queue.Queue()
main_thread = threading.main_thread().ident
running = threading.Event()
# Whether code ran since the last file was opened.
worked = False


def fresh_names():
    return {
        "__name__": "dsh",
        "bpy": bpy,
        "bmesh": bmesh,
        "math": math,
        "mathutils": mathutils,
        "np": numpy,
        "numpy": numpy,
        "Vector": mathutils.Vector,
        "Matrix": mathutils.Matrix,
        "Euler": mathutils.Euler,
        "Quaternion": mathutils.Quaternion,
        "organic": organic,
        "brush": brush,
        "pick_brush": pick_brush,
        "on_screen": on_screen,
        "clean_mesh": clean_mesh,
        "unwrap": unwrap,
        "surface_map": surface_map,
        "skin_map": skin_map,
        "bake_detail": bake_detail,
        "noise": noise,
        "pores": pores,
    }


def window_context():
    """A window and a 3D viewport, which many operators need and a timer lacks."""
    for window in bpy.context.window_manager.windows:
        for area in window.screen.areas:
            if area.type == "VIEW_3D":
                for region in area.regions:
                    if region.type == "WINDOW":
                        return {"window": window, "area": area, "region": region}
    windows = bpy.context.window_manager.windows
    return {"window": windows[0]} if windows else {}


def own_lines(error):
    """The traceback without this file's own frames."""
    frames = [frame for frame in traceback.extract_tb(error.__traceback__) if frame.filename != __file__]
    lines = traceback.format_list(frames) + traceback.format_exception_only(type(error), error)
    return "".join(lines).strip()


def run(code, title):
    # New names each time: after an undo, one that is kept could lead to memory
    # Blender has freed.
    printed, names = io.StringIO(), fresh_names()
    error, saved = None, []
    note = lambda *_: saved.append(True)
    bpy.app.handlers.save_post.append(note)
    running.set()
    try:
        with contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
            with bpy.context.temp_override(**window_context()):
                exec(compile(code, "<code>", "exec"), names)
    except BaseException as caught:  # The code may also exit or be interrupted.
        error = own_lines(caught)
    finally:
        running.clear()
        # Opening a file removes it.
        with contextlib.suppress(ValueError):
            bpy.app.handlers.save_post.remove(note)
    # A step to undo would mark a file that was just saved as changed.
    if not saved:
        with contextlib.suppress(Exception), bpy.context.temp_override(**window_context()):
            bpy.ops.ed.undo_push(message=title or "DSH")
    text = printed.getvalue()
    if len(text) > OUTPUT_LIMIT:
        text = text[:OUTPUT_LIMIT] + f"\n… {len(text) - OUTPUT_LIMIT} more characters"
    return text, error


def rounded(values):
    return [round(float(value), 4) for value in values]


def faults(mesh):
    """What usually spoils a mesh, such as a hole nobody meant."""
    if len(mesh.vertices) > CHECKED_VERTICES:
        return {}
    shape = bmesh.new()
    try:
        shape.from_mesh(mesh)
        found = {
            "open_edges": sum(1 for edge in shape.edges if edge.is_boundary),
            "edges_with_over_two_faces": sum(1 for edge in shape.edges if len(edge.link_faces) > 2),
            "loose_vertices": sum(1 for vertex in shape.verts if not vertex.link_edges),
            "flat_faces": sum(1 for face in shape.faces if face.calc_area() < 1e-10),
        }
        if not found["open_edges"] and shape.calc_volume(signed=True) < 0:
            found["faces_pointing_inward"] = len(shape.faces)
    finally:
        shape.free()
    return {name: count for name, count in found.items() if count}


def take_in_edits():
    """A mesh in edit mode keeps its changes to itself until they are asked for."""
    for item in bpy.context.view_layer.objects:
        if item.mode == "EDIT":
            item.update_from_editmode()
    bpy.context.view_layer.update()


def scene_summary():
    take_in_edits()
    scene = bpy.context.scene
    depsgraph = bpy.context.evaluated_depsgraph_get()
    listed = []
    for item in list(scene.objects)[:LISTED_OBJECTS]:
        entry = {"name": item.name, "type": item.type, "location": rounded(item.matrix_world.translation)}
        if item.parent:
            entry["parent"] = item.parent.name
        if not item.visible_get():
            entry["hidden"] = True
        if item.type in SOLID:
            entry["size"] = rounded(item.dimensions)
            entry["materials"] = [slot.material.name for slot in item.material_slots if slot.material]
        if item.type == "MESH":
            # In edit mode the evaluated mesh is empty.
            result = item.data if item.mode == "EDIT" else item.evaluated_get(depsgraph).data
            entry["vertices"], entry["faces"] = len(result.vertices), len(result.polygons)
            entry.update(faults(result))
        if item.modifiers:
            entry["modifiers"] = [f"{one.name} ({one.type})" for one in item.modifiers]
        listed.append(entry)
    active = bpy.context.view_layer.objects.active
    return {
        "file": bpy.data.filepath or None,
        "unsaved_changes": unsaved(),
        "mode": active.mode if active else "OBJECT",
        "active": active.name if active else None,
        "camera": scene.camera.name if scene.camera else None,
        "engine": scene.render.engine,
        "objects": listed,
        "objects_not_listed": max(0, len(scene.objects) - LISTED_OBJECTS),
    }


def bounds_of(items):
    depsgraph = bpy.context.evaluated_depsgraph_get()
    corners = []
    for item in items:
        shown = item.evaluated_get(depsgraph)
        # Blender 5 gives a box that is too large for evaluated curves.
        outline = item.bound_box if item.type == "CURVE" else shown.bound_box
        if item.type == "MESH" and item.mode != "EDIT" and len(shown.data.vertices) > 8:
            # A box would leave much room around something round.
            vertices = shown.data.vertices
            outline = [vertices[index].co for index in range(0, len(vertices), max(1, len(vertices) // 2000))]
        corners += [shown.matrix_world @ mathutils.Vector(corner) for corner in outline]
    if not corners:
        return mathutils.Vector((0, 0, 0)), [mathutils.Vector((1, 1, 1)), mathutils.Vector((-1, -1, -1))]
    low = mathutils.Vector(min(corner[axis] for corner in corners) for axis in range(3))
    high = mathutils.Vector(max(corner[axis] for corner in corners) for axis in range(3))
    return (low + high) / 2, corners


def place_camera(camera, view, center, corners):
    """Look at all `corners` from the side `view`, as close as they fit."""
    away = mathutils.Vector(VIEWS[view]).normalized()
    turned = away.to_track_quat("Z", "X" if abs(away.z) > 0.99 else "Y")
    if abs(away.z) > 0.99:
        turned = mathutils.Euler((0 if away.z > 0 else math.pi, 0, 0)).to_quaternion()
    side, up = turned @ mathutils.Vector((1, 0, 0)), turned @ mathutils.Vector((0, 1, 0))
    spread = [corner - center for corner in corners]
    half = max(max(abs(one.dot(side)), abs(one.dot(up))) for one in spread) or 1.0
    deep = max(one.dot(away) for one in spread)
    if "perspective" in view:
        camera.data.type, camera.data.lens = "PERSP", 70
        slope = math.tan(camera.data.angle / 2)
        far = max(one.dot(away) + max(abs(one.dot(side)), abs(one.dot(up))) * 1.08 / slope for one in spread)
    else:
        camera.data.type, camera.data.ortho_scale = "ORTHO", half * 2.16
        far = deep + half * 2 + 1
    camera.data.clip_start, camera.data.clip_end = max(far / 1000, 1e-4), far * 4 + 100
    camera.matrix_world = mathutils.Matrix.Translation(center + away * far) @ turned.to_matrix().to_4x4()


def eevee():
    engines = bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items.keys()
    return "BLENDER_EEVEE_NEXT" if "BLENDER_EEVEE_NEXT" in engines else "BLENDER_EEVEE"


def dress(stage, scene, shading, has_light):
    """Set a picture's look: clay with outlines, or materials in light."""
    look = stage.display.shading
    if shading == "solid":
        stage.render.engine = "BLENDER_WORKBENCH"
        look.light, look.color_type = "STUDIO", "MATERIAL"
        look.show_cavity, look.cavity_type = True, "BOTH"
        look.show_object_outline = True
        stage.world = bpy.data.worlds.new("DSH background")
        stage.world.color = (0.13, 0.13, 0.14)
        stage.view_settings.view_transform = "Standard"
        return []
    stage.render.engine = eevee()
    stage.view_settings.view_transform = scene.view_settings.view_transform
    stage.view_settings.look = scene.view_settings.look
    stage.view_settings.exposure = scene.view_settings.exposure
    stage.world = scene.world
    if has_light:
        return []
    added = []
    # From the front right, a weaker one from the front left, and one from behind.
    for turn, strength in (((0.9, 0.0, 0.55), 2.6), ((1.2, 0.0, -0.8), 1.1), ((1.0, 0.0, 2.6), 1.6)):
        lamp = bpy.data.objects.new("DSH light", bpy.data.lights.new("DSH light", "SUN"))
        lamp.data.energy, lamp.data.angle, lamp.rotation_euler = strength, 0.35, turn
        stage.collection.objects.link(lamp)
        added.append(lamp)
    return added


def picture(views, focus, around, shading, size, path):
    """Take `views` in a scene of its own, which shares the objects, so that the
    person's render settings and camera stay as they are."""
    scene, layer = bpy.context.scene, bpy.context.view_layer
    take_in_edits()
    shown = [item for item in layer.objects if item.visible_get()]
    missing = [name for name in focus if name not in layer.objects]
    framed = [item for item in shown if item.name in focus] if focus else [i for i in shown if i.type in SOLID]
    center, corners = bounds_of(framed)
    if around:
        center, radius = mathutils.Vector(around[:3]), around[3]
        corners = [center + radius * mathutils.Vector(side) for side in VIEWS.values()]
    stage = bpy.data.scenes.new("DSH pictures")
    camera = bpy.data.objects.new("DSH camera", bpy.data.cameras.new("DSH camera"))
    stage.collection.objects.link(camera)
    extra, shots = [], []
    try:
        for item in shown:
            stage.collection.objects.link(item)
        extra = dress(stage, scene, shading, any(item.type == "LIGHT" for item in shown))
        stage.render.film_transparent = False
        stage.render.image_settings.file_format = "PNG"
        stage.render.resolution_percentage = 100
        for index, view in enumerate(views):
            own = view == "camera" and scene.camera is not None
            stage.camera = scene.camera if own else camera
            if not own:
                place_camera(camera, view if view in VIEWS else "perspective", center, corners)
            stage.render.resolution_x, stage.render.resolution_y = size, size
            if own:
                wide, high = scene.render.resolution_x, scene.render.resolution_y
                stage.render.resolution_x = round(size * min(1, wide / high))
                stage.render.resolution_y = round(size * min(1, high / wide))
            stage.render.filepath = f"{path}.{index}.png"
            bpy.ops.render.render(write_still=True, scene=stage.name)
            shots.append(stage.render.filepath)
        join(shots, size, path)
    finally:
        for lamp in extra:
            bpy.data.lights.remove(lamp.data)
        if stage.world and stage.world != scene.world:
            bpy.data.worlds.remove(stage.world)
        bpy.data.cameras.remove(camera.data)
        bpy.data.scenes.remove(stage)
        for shot in shots:
            with contextlib.suppress(OSError):
                os.remove(shot)
    return missing


def join(shots, size, path):
    columns = 1 if len(shots) == 1 else 2
    rows = math.ceil(len(shots) / columns)
    gap = 4 if len(shots) > 1 else 0
    sheet = numpy.ones((rows * (size + gap) - gap, columns * (size + gap) - gap, 4), dtype=numpy.float32)
    for index, shot in enumerate(shots):
        image = bpy.data.images.load(shot, check_existing=False)
        try:
            wide, high = image.size
            pixels = numpy.empty(wide * high * 4, dtype=numpy.float32)
            image.pixels.foreach_get(pixels)
        finally:
            bpy.data.images.remove(image)
        # Rows count from the bottom.
        left = (index % columns) * (size + gap) + (size - wide) // 2
        low = (rows - 1 - index // columns) * (size + gap) + (size - high) // 2
        sheet[low:low + high, left:left + wide] = pixels.reshape(high, wide, 4)
    image = bpy.data.images.new("DSH pictures", sheet.shape[1], sheet.shape[0], alpha=False)
    try:
        image.pixels.foreach_set(sheet.ravel())
        image.filepath_raw, image.file_format = path, "PNG"
        image.save()
    finally:
        bpy.data.images.remove(image)


def unsaved():
    return bpy.data.is_dirty


def open_file(path):
    global worked
    if worked and unsaved():
        return "The open scene has changes that are not saved. Save it first, or say so to the person."
    try:
        bpy.ops.wm.open_mainfile(filepath=path)
    except RuntimeError as caught:
        return str(caught).strip()
    worked = False
    return None


def answer(request):
    global worked
    reply = {"id": request.get("id"), "pid": os.getpid()}
    if request.get("file"):
        reply["error"] = open_file(request["file"])
        if reply["error"]:
            return reply
    if request.get("code"):
        worked = True
        reply["output"], reply["error"] = run(request["code"], request.get("title"))
    reply["scene"] = scene_summary()
    if request.get("views") and request.get("path"):
        try:
            missing = picture(
                request["views"], request.get("focus", []), request.get("around"), request.get("shading", "solid"),
                request.get("size", 640), request["path"],
            )
            reply["picture"] = request["path"]
            if missing:
                reply["not_found"] = missing
        except Exception as caught:
            reply["picture_error"] = f"{type(caught).__name__}: {caught}"
    reply["blender"] = bpy.app.version_string
    return reply


def work():
    """Answer what has arrived. Blender calls this from its main thread."""
    with contextlib.suppress(queue.Empty):
        while True:
            request, send = requests.get_nowait()
            try:
                reply = answer(request)
            except BaseException as caught:  # Blender ends a timer that raises.
                reply = {"id": request.get("id"), "error": own_lines(caught)}
            send(reply)
    return 0.05


def interrupt():
    """End code that still runs, as Control-C would, and leave out what waits."""
    with contextlib.suppress(queue.Empty):
        while True:
            requests.get_nowait()
    if running.is_set():
        ctypes.pythonapi.PyThreadState_SetAsyncExc(ctypes.c_ulong(main_thread), ctypes.py_object(KeyboardInterrupt))


def listen_to(connection):
    def send(reply):
        with contextlib.suppress(OSError):
            connection.sendall((json.dumps(reply, default=str) + "\n").encode())

    with connection, connection.makefile("r", encoding="utf-8") as lines:
        send({"pid": os.getpid(), "blender": bpy.app.version_string})
        for line in lines:
            request = json.loads(line)
            if request.get("stop"):
                interrupt()
            else:
                requests.put((request, send))


def stay_connected(path):
    """DSH may be closed and opened again while Blender runs."""
    # The path of a socket may have at most 103 bytes, and DSH's folder is often
    # longer: this thread, and no other, makes that folder its working folder.
    folder, name = os.path.split(path)
    with contextlib.suppress(OSError, AttributeError):
        if ctypes.CDLL(None).pthread_chdir_np(os.fsencode(folder)) == 0:
            path = name
    while True:
        with contextlib.suppress(OSError, ValueError):
            connection = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            connection.connect(path)
            listen_to(connection)
        time.sleep(0.5)


def stay_awake():
    """macOS slows down a program whose window is covered. The Mac may still sleep."""
    objc = ctypes.cdll.LoadLibrary(ctypes.util.find_library("objc"))
    objc.objc_getClass.restype = objc.sel_registerName.restype = ctypes.c_void_p
    send = ctypes.cast(objc.objc_msgSend, ctypes.c_void_p).value
    plain = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p)(send)
    named = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_char_p)(send)
    begin = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint64, ctypes.c_void_p)(send)
    selector = lambda name: objc.sel_registerName(name)
    reason = named(objc.objc_getClass(b"NSString"), selector(b"stringWithUTF8String:"), b"DSH works in this Blender")
    process = plain(objc.objc_getClass(b"NSProcessInfo"), selector(b"processInfo"))
    user_initiated_allowing_idle_sleep = 0x00FFFFFF & ~(1 << 20)
    activity = begin(process, selector(b"beginActivityWithOptions:reason:"), user_initiated_allowing_idle_sleep, reason)
    plain(activity, selector(b"retain"))


def without_splash():
    """Leave out the welcome picture, which would cover the model, this once."""
    preferences = bpy.context.preferences
    shown, changed = preferences.view.show_splash, preferences.is_dirty

    def restore():
        preferences.view.show_splash = shown
        preferences.is_dirty = changed

    preferences.view.show_splash = False
    bpy.app.timers.register(restore, first_interval=2)


def start():
    own = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if "--dsh-socket" not in own:
        return
    path = own[own.index("--dsh-socket") + 1]
    with contextlib.suppress(Exception):
        stay_awake()
    threading.Thread(target=stay_connected, args=(path,), daemon=True).start()
    # Without a window Blender has no timers; the tests call `work` themselves.
    if not bpy.app.background:
        without_splash()
        bpy.app.timers.register(work, persistent=True)


start()
