"""Blender's own brushes, ready by name in the code DSH runs in Blender.

`brush` draws one stroke on a mesh. `pick_brush` and `on_screen` are for strokes by
hand with the pointer, which some brushes need.
"""

import contextlib
import ctypes
import ctypes.util
import math

import bpy
import mathutils
import numpy
from bpy_extras import view3d_utils

# What a brush belongs to: the type of object, the mode, the file of its brushes and
# the settings that hold the brush.
USES = {
    "sculpt": ("MESH", "SCULPT", "mesh_sculpt", "sculpt"),
    "texture": ("MESH", "TEXTURE_PAINT", "mesh_texture", "image_paint"),
    "vertex": ("MESH", "VERTEX_PAINT", "mesh_vertex", "vertex_paint"),
    "weight": ("MESH", "WEIGHT_PAINT", "mesh_weight", "weight_paint"),
    "hair": ("CURVES", "SCULPT_CURVES", "curve_sculpt", "curves_sculpt"),
    "pencil": ("GREASEPENCIL", "PAINT_GREASE_PENCIL", "gp_draw", "gpencil_paint"),
    "pencil_sculpt": ("GREASEPENCIL", "SCULPT_GREASE_PENCIL", "gp_sculpt", "gpencil_sculpt_paint"),
}
# The operators that take a whole stroke from code. The other uses need a pointer.
STROKES = {
    "sculpt": "sculpt.brush_stroke",
    "texture": "paint.image_paint",
    "vertex": "paint.vertex_paint",
    "weight": "paint.weight_paint",
}
# Sculpting brushes that carry the surface along with the stroke.
CARRYING = {"GRAB", "SNAKE_HOOK", "ELASTIC_DEFORM", "THUMB", "NUDGE", "POSE", "BOUNDARY", "ROTATE"}


def _viewport():
    context = bpy.context
    for window in [context.window, *context.window_manager.windows]:
        for area in window.screen.areas if window else []:
            if area.type == "VIEW_3D":
                region = next(one for one in area.regions if one.type == "WINDOW")
                return {"window": window, "area": area, "region": region}
    raise RuntimeError("this needs a 3D viewport in Blender's window")


def _spaced(points, gap):
    """`points` with more between them, at most `gap` apart. Each with its share
    of the way from the first to the last."""
    lengths = [0.0]
    for before, after in zip(points, points[1:]):
        lengths.append(lengths[-1] + (after - before).length)
    whole = lengths[-1]
    steps = min(max(math.ceil(whole / gap), 1), 400) if whole else 0
    spaced = []
    for step in range(steps + 1):
        at = whole * step / max(steps, 1)
        index = next((i for i in range(1, len(lengths)) if lengths[i] >= at - 1e-9), 0)
        part = (at - lengths[index - 1]) / max(lengths[index] - lengths[index - 1], 1e-9) if index else 0
        spaced.append((points[max(index - 1, 0)].lerp(points[index], part), step / max(steps, 1)))
    return spaced


def pick_brush(kind, use="sculpt", item=None):
    """Put the brush called `kind` in hand for strokes with the pointer, with `item`
    (the active object) in the mode it belongs to. Returns the brush, whose `size`,
    `strength` and `color` can be set.

    `use` is sculpt, texture, vertex or weight for a mesh, hair for hair curves,
    and pencil or pencil_sculpt for grease pencil.
    """
    if use not in USES:
        raise ValueError(f"unknown use {use!r}: use one of {', '.join(USES)}")
    type_, mode, file, holder = USES[use]
    item = item or bpy.context.view_layer.objects.active
    if item is None or item.type != type_:
        raise ValueError(f"use={use!r} needs an object of type {type_}: make one active, or pass item=")
    with bpy.context.temp_override(**_viewport()):
        if bpy.context.view_layer.objects.active != item or item.mode != mode:
            if bpy.context.mode != "OBJECT":
                bpy.ops.object.mode_set(mode="OBJECT")
            bpy.context.view_layer.objects.active = item
            item.select_set(True)
            bpy.ops.object.mode_set(mode=mode)
        library = f"brushes/essentials_brushes-{file}.blend"
        with bpy.data.libraries.load(f"{bpy.utils.system_resource('DATAFILES')}/assets/{library}", assets_only=True) as (there, _):
            kinds = sorted(there.brushes)
        if kind not in kinds:
            raise ValueError(f"Blender has no brush {kind!r} for {use}, only {', '.join(kinds)}")
        bpy.ops.brush.asset_activate(
            asset_library_type="ESSENTIALS", relative_asset_identifier=f"{library}/Brush/{kind}"
        )
        return getattr(bpy.context.tool_settings, holder).brush


def brush(kind, points, size, strength=0.5, pressure=1.0, mirror=True, invert=False, smooth=False,
          item=None, use="sculpt", color=None, side=None):
    """One stroke with a brush of Blender's over the mesh `item` (the active one):
    `kind` is its name, such as "Clay Strips", "Draw", "Crease Sharp" or "Grab".

    `points` are places on or near the surface, in world space; one alone is a
    dab. `size` is the brush's radius in meters. `pressure` is one value, or a
    list of them spread over the stroke. `invert` does the opposite, such as
    carving where the brush would build up, and `smooth` smooths instead. With
    Grab, Snake Hook and the like the first point is the place taken hold of, and
    the others are where it is pulled to, also off the surface.

    `use` is sculpt, or texture, vertex or weight for painting, with `color` for
    the first two. `side` is the direction the stroke is seen from, such as
    (0, -1, 0) for the front; without it, that is straight above the surface.
    """
    if use not in STROKES:
        raise ValueError(f"use={use!r} takes no strokes from code: pick_brush, then draw with the pointer")
    points = [mathutils.Vector(point) for point in ([points] if numpy.isscalar(points[0]) else points)]
    pressures = [pressure] if numpy.isscalar(pressure) else list(pressure)
    tool = pick_brush(kind, use, item)
    with bpy.context.temp_override(**_viewport()):
        _stroke(tool, use, points, size, strength, pressures, mirror, invert, smooth, color, side)
        if not bpy.app.background:
            # The person sees each stroke arrive instead of all of them at the end.
            with contextlib.suppress(RuntimeError):
                bpy.ops.wm.redraw_timer(type="DRAW_WIN_SWAP", iterations=1)


def _stroke(tool, use, points, size, strength, pressures, mirror, invert, smooth, color, side):
    context = bpy.context
    item = context.view_layer.objects.active
    settings = getattr(context.tool_settings, USES[use][3])
    carries = use == "sculpt" and tool.sculpt_brush_type in CARRYING
    surface, out, to_item = _surface(item), item.matrix_world, item.matrix_world.inverted()
    found = [surface.find_nearest(to_item @ point) for point in points]
    normal = mathutils.Vector()
    for _, facing, _, _ in found[:1] if carries else found:
        normal += facing
    away = (out.to_3x3() @ normal).normalized() if normal.length > 1e-6 else mathutils.Vector((0, -1, 0))
    if carries:
        points[0] = out @ found[0][0]
    else:
        points = [out @ place for place, _, _, _ in found]
    pull = points[-1] - points[0]
    if side:
        away = mathutils.Vector(side).normalized()
    elif carries and pull.length > 1e-9:
        # A drag moves things across the view, never towards it.
        away = away - pull * (away.dot(pull) / pull.length_squared)
        away = away.normalized() if away.length > 1e-3 else pull.orthogonal().normalized()

    region, view = context.region, context.area.spaces.active.region_3d
    kept = (view.view_perspective, view.view_rotation.copy(), view.view_location.copy(), view.view_distance)
    unified = getattr(settings, "unified_paint_settings", None) or context.tool_settings.unified_paint_settings
    saved = [(unified, "use_unified_size"), (unified, "use_unified_strength"), (unified, "use_unified_color"),
             (tool, "strength"), (tool, "size"), (tool, "use_locked_size"), (item, "use_mesh_mirror_x")]
    saved = [(owner, name, getattr(owner, name)) for owner, name in saved if hasattr(owner, name)]
    try:
        view.view_perspective = "ORTHO"
        view.view_rotation = away.to_track_quat("Z", "Y")
        view.view_location = points[0]
        # The brush is a fixed part of the view, so that Blender's own limits on
        # its size in pixels never matter.
        view.view_distance = size * 12
        view.update()
        flat = lambda point: view3d_utils.location_3d_to_region_2d(region, view, point)
        across = view.view_rotation @ mathutils.Vector((1, 0, 0))
        radius = (flat(points[0] + across * size) - flat(points[0])).length
        for owner, name, _ in saved[:3]:
            setattr(owner, name, False)
        if hasattr(tool, "use_locked_size"):
            tool.use_locked_size = "VIEW"
        # The size was the radius before Blender 5.
        tool.size = max(1, round(radius * (2 if bpy.app.version >= (5, 0, 0) else 1)))
        tool.strength = strength
        if color is not None:
            tool.color = color[:3]
        item.use_mesh_mirror_x = mirror
        # Blender prepares these curves for strokes by hand only, and crashes
        # in a stroke from code without them.
        for name in ("curve_size", "curve_strength", "curve_jitter", "curve_distance_falloff"):
            if curve := getattr(tool, name, None):
                curve.initialize()
        steps = _spaced(points, size * (0.1 if carries else 0.2))
        known = bpy.types.OperatorStrokeElement.bl_rna.properties.keys()
        stroke = []
        for index, (point, share) in enumerate(steps):
            if not carries:
                point = out @ surface.find_nearest(to_item @ point)[0]
            at = share * (len(pressures) - 1)
            force = pressures[int(at)] + (pressures[min(int(at) + 1, len(pressures) - 1)] - pressures[int(at)]) * (at % 1)
            place = flat(point)
            one = {
                "name": "", "location": to_item @ point, "mouse": place, "mouse_event": place, "pressure": force,
                "size": radius, "x_tilt": 0, "y_tilt": 0, "time": index * 0.01, "is_start": index == 0,
            }
            stroke.append({key: value for key, value in one.items() if key in known})
        group, name = STROKES[use].split(".")
        mode = "SMOOTH" if smooth else "INVERT" if invert else "NORMAL"
        getattr(getattr(bpy.ops, group), name)(stroke=stroke, mode=mode)
    finally:
        for owner, name, value in saved:
            setattr(owner, name, value)
        view.view_perspective, view.view_rotation, view.view_location, view.view_distance = kept
        view.update()


def _surface(item):
    """The mesh as it is now, for finding places on it."""
    points = numpy.empty(len(item.data.vertices) * 3, dtype=numpy.float32)
    item.data.vertices.foreach_get("co", points)
    faces = [tuple(face.vertices) for face in item.data.polygons]
    return mathutils.bvhtree.BVHTree.FromPolygons(points.reshape(-1, 3).tolist(), faces)


def on_screen(points=None):
    """Where things are in Blender's window, in thousandths of it from the top left,
    as `click`, `drag`, `gesture` and `move_cursor` take them with
    `normalized: true`, and `draw` with the whole picture as its canvas of 1000 by
    1000.

    With `points` in world space: the place of each in the 3D viewport, or None
    where it is out of sight of the view. Without: the parts of the window as
    (left, top, right, bottom), by editor and region.
    """
    if bpy.app.background:
        raise RuntimeError("this Blender has no window")
    window = bpy.context.window_manager.windows[0]
    high, bar = _frame()
    spot = lambda x, y: (round(x / window.width * 1000, 1), round((bar + (window.height - y) / window.height * (high - bar)) / high * 1000, 1))
    if points is None:
        parts = {}
        for area in window.screen.areas:
            for region in area.regions:
                if region.width > 1 and region.height > 1:
                    corner = (region.x, region.y + region.height), (region.x + region.width, region.y)
                    parts[f"{area.type} {region.type}"] = (*spot(*corner[0]), *spot(*corner[1]))
        return parts
    place = _viewport()
    region, view = place["region"], place["area"].spaces.active.region_3d
    view.update()
    found = []
    for point in points:
        flat = view3d_utils.location_3d_to_region_2d(region, view, mathutils.Vector(point))
        seen = flat and 0 <= flat.x <= region.width and 0 <= flat.y <= region.height
        found.append(spot(region.x + flat.x, region.y + flat.y) if seen else None)
    return found


def _frame():
    """The height of Blender's window and of its title bar, in points."""
    objc = ctypes.cdll.LoadLibrary(ctypes.util.find_library("objc"))
    objc.objc_getClass.restype = objc.sel_registerName.restype = ctypes.c_void_p
    send = ctypes.cast(objc.objc_msgSend, ctypes.c_void_p).value
    numbers = ctypes.c_double * 4

    class Rect(ctypes.Structure):
        _fields_ = [("all", numbers)]

    plain = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p)(send)
    chosen = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong)(send)
    rect = ctypes.CFUNCTYPE(Rect, ctypes.c_void_p, ctypes.c_void_p)(send)
    selector = objc.sel_registerName
    application = plain(objc.objc_getClass(b"NSApplication"), selector(b"sharedApplication"))
    main = plain(application, selector(b"mainWindow")) or chosen(
        plain(application, selector(b"windows")), selector(b"objectAtIndex:"), 0
    )
    frame = rect(main, selector(b"frame")).all
    content = rect(plain(main, selector(b"contentView")), selector(b"frame")).all
    return frame[3], frame[3] - content[3]
