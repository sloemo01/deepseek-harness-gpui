"""What turns a sculpt into a finished model, ready by name in the code DSH runs
in Blender: clean faces, a flat layout for textures, and maps to paint on.
"""

import contextlib
import math

import bmesh
import bpy
import mathutils
import numpy

# The maps of a skin: whether the pixels are colors, and the value to begin with.
MAPS = {"color": (True, (0.8, 0.8, 0.8)), "roughness": (False, 0.5), "bump": (False, 0.5), "normal": (False, (0.5, 0.5, 1.0))}


def _only(item):
    """Make `item` the one selected object, in object mode."""
    if bpy.context.mode != "OBJECT":
        bpy.ops.object.mode_set(mode="OBJECT")
    for other in bpy.context.view_layer.objects:
        other.select_set(other == item)
    bpy.context.view_layer.objects.active = item


def clean_mesh(item, faces=12000, mirror=True):
    """Give the sculpt `item` a new mesh of about `faces` even quads that follow its
    form, as animation and textures need it. The sculpt stays, hidden, under its
    name with " sculpt" added. Returns `item`."""
    _only(item)
    sculpt = item.copy()
    sculpt.data, sculpt.name = item.data.copy(), item.name + " sculpt"
    bpy.context.scene.collection.objects.link(sculpt)
    # QuadriFlow refuses a mesh with a single edge below 0.1 mm, and takes long
    # for very fine ones.
    larger, fine = 10 / max(*item.dimensions, 1e-6), 60_000
    item.data.transform(mathutils.Matrix.Scale(larger, 4))
    if len(item.data.polygons) > fine:
        area = sum(face.area for face in item.data.polygons)
        item.data.remesh_voxel_size = math.sqrt(area / fine)
        item.data.remesh_voxel_adaptivity = 0
        bpy.ops.object.voxel_remesh()
    shape = bmesh.new()
    shape.from_mesh(item.data)
    bmesh.ops.remove_doubles(shape, verts=shape.verts, dist=0.0005)
    shape.to_mesh(item.data)
    shape.free()
    done = bpy.ops.object.quadriflow_remesh(
        target_faces=faces, use_mesh_symmetry=mirror, use_preserve_boundary=True, smooth_normals=True, seed=1
    )
    item.data.transform(mathutils.Matrix.Scale(1 / larger, 4))
    if "FINISHED" not in done or len(item.data.polygons) < faces / 4:
        raise RuntimeError("the sculpt is not one closed surface, so it has no clean faces: look at its faults first")
    fit = item.modifiers.new("Fit", "SHRINKWRAP")
    fit.target, fit.wrap_method = sculpt, "NEAREST_SURFACEPOINT"
    bpy.ops.object.modifier_apply(modifier=fit.name)
    item.data.shade_smooth()
    sculpt.hide_set(True)
    sculpt.hide_render = True
    return item


def unwrap(item, seams, margin=0.004):
    """Lay the surface of `item` out flat for textures, cut along `seams`. Each seam
    is a line of places in world space, and runs along the edges nearest to it.
    Put seams where nobody looks, such as the back of a head. Returns how much
    of the picture the surface fills, from 0 to 1."""
    _only(item)
    shape = bmesh.new()
    shape.from_mesh(item.data)
    shape.verts.ensure_lookup_table()
    tree = mathutils.kdtree.KDTree(len(shape.verts))
    for vertex in shape.verts:
        tree.insert(vertex.co, vertex.index)
    tree.balance()
    inward = item.matrix_world.inverted()
    for edge in shape.edges:
        edge.seam = False
    for seam in seams:
        places = [inward @ mathutils.Vector(place) for place in seam]
        stops = [tree.find(place)[1] for place in places]
        for start, end, before, after in zip(stops, stops[1:], places, places[1:]):
            _cut(shape, start, end, before, after)
    shape.to_mesh(item.data)
    shape.free()
    if not item.data.uv_layers:
        item.data.uv_layers.new(name="Layout")
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.unwrap(method="MINIMUM_STRETCH", margin=margin)
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.average_islands_scale()
    bpy.ops.uv.pack_islands(margin=margin, rotate=True)
    bpy.ops.object.mode_set(mode="OBJECT")
    _, _, covered = surface_map(item, 256)
    return round(float(covered.mean()), 2)


def _cut(shape, start, end, before, after):
    """Mark the shortest way along edges from `start` to `end`, close to a line."""
    import heapq

    line = after - before
    def off(place):
        share = max(0, min(1, (place - before).dot(line) / max(line.length_squared, 1e-12)))
        return (place - before - line * share).length

    best, came, queue = {start: 0.0}, {}, [(0.0, start)]
    while queue:
        far, index = heapq.heappop(queue)
        if index == end:
            break
        if far > best[index]:
            continue
        vertex = shape.verts[index]
        for edge in vertex.link_edges:
            other = edge.other_vert(vertex)
            way = far + edge.calc_length() + 2 * off(other.co)
            if way < best.get(other.index, math.inf):
                best[other.index], came[other.index] = way, edge
                heapq.heappush(queue, (way, other.index))
    while end != start and end in came:
        came[end].seam = True
        end = came[end].other_vert(shape.verts[end]).index


def surface_map(item, size=2048):
    """For a picture of `size` by `size` laid on `item`: the place in world space and
    the direction of the surface at every pixel, and whether the surface is there.
    Arrays of rows from the bottom, for working out textures with numpy."""
    mesh = item.data
    mesh.calc_loop_triangles()
    count = len(mesh.loop_triangles)
    corners, points = numpy.empty(count * 3, numpy.int32), numpy.empty(count * 3, numpy.int32)
    mesh.loop_triangles.foreach_get("loops", corners)
    mesh.loop_triangles.foreach_get("vertices", points)
    flat = numpy.empty(len(mesh.loops) * 2, numpy.float32)
    mesh.uv_layers.active.data.foreach_get("uv", flat)
    place = numpy.empty(len(mesh.vertices) * 3, numpy.float32)
    mesh.vertices.foreach_get("co", place)
    facing = numpy.empty(len(mesh.vertices) * 3, numpy.float32)
    mesh.vertices.foreach_get("normal", facing)
    world = numpy.array(item.matrix_world, dtype=numpy.float32)
    place = place.reshape(-1, 3) @ world[:3, :3].T + world[:3, 3]
    facing = facing.reshape(-1, 3) @ numpy.linalg.inv(world[:3, :3])
    flat, points = flat.reshape(-1, 2)[corners].reshape(-1, 3, 2) * size - 0.5, points.reshape(-1, 3)
    places, ways = numpy.zeros((size, size, 3), numpy.float32), numpy.zeros((size, size, 3), numpy.float32)
    covered = numpy.zeros((size, size), bool)
    first = numpy.clip(numpy.floor(flat.min(axis=1)).astype(int), 0, size - 1)
    last = numpy.clip(numpy.ceil(flat.max(axis=1)).astype(int), 0, size - 1)
    spans = last - first + 1
    # Triangles of about one size in pixels are worked out together.
    for span in numpy.unique(numpy.maximum(spans[:, 0], spans[:, 1])):
        group = numpy.flatnonzero(numpy.maximum(spans[:, 0], spans[:, 1]) == span)
        across, down = numpy.meshgrid(numpy.arange(span), numpy.arange(span))
        for part in numpy.array_split(group, max(1, len(group) * span * span // 4_000_000)):
            x, y = first[part, 0, None] + across.ravel(), first[part, 1, None] + down.ravel()
            a, b, c = flat[part, 0, None], flat[part, 1, None], flat[part, 2, None]
            whole = (b[..., 0] - a[..., 0]) * (c[..., 1] - a[..., 1]) - (c[..., 0] - a[..., 0]) * (b[..., 1] - a[..., 1])
            whole = numpy.where(numpy.abs(whole) < 1e-9, 1e-9, whole)
            v = ((x - a[..., 0]) * (c[..., 1] - a[..., 1]) - (c[..., 0] - a[..., 0]) * (y - a[..., 1])) / whole
            w = ((b[..., 0] - a[..., 0]) * (y - a[..., 1]) - (x - a[..., 0]) * (b[..., 1] - a[..., 1])) / whole
            inside = (v >= -1e-4) & (w >= -1e-4) & (v + w <= 1.0001) & (x < size) & (y < size)
            rows, cells = numpy.nonzero(inside)
            share = numpy.stack([1 - v - w, v, w], axis=-1)[rows, cells][..., None]
            near = points[part][rows]
            to = y[rows, cells], x[rows, cells]
            places[to] = (place[near] * share).sum(axis=1)
            ways[to] = (facing[near] * share).sum(axis=1)
            covered[to] = True
    ways /= numpy.maximum(numpy.linalg.norm(ways, axis=-1, keepdims=True), 1e-9)
    return places, ways, covered


def _random(cells, seed):
    """An even random number from 0 to 1 for every cell, the same on every call."""
    mixed = cells[..., 0] * 73856093 ^ cells[..., 1] * 19349663 ^ cells[..., 2] * 83492791 ^ (seed * 2654435761 & 0xFFFFFFFF)
    mixed = (mixed & 0xFFFFFFFF).astype(numpy.uint64)
    for _ in range(2):
        mixed = ((mixed >> 16) ^ mixed) * 0x45D9F3B & 0xFFFFFFFF
    return (((mixed >> 16) ^ mixed) / 0xFFFFFFFF).astype(numpy.float32)


def _corners():
    return [numpy.array((x, y, z)) for x in (0, 1) for y in (0, 1) for z in (0, 1)]


def noise(places, size, seed=0):
    """Soft spots of about `size` meters at `places`, from -1 to 1. It depends on
    the place in space and not on the layout, so seams do not show in it."""
    at = numpy.asarray(places, dtype=numpy.float64) / size
    cell = numpy.floor(at).astype(numpy.int64)
    share = (at - cell).astype(numpy.float32)
    share = share * share * (3 - 2 * share)
    total = numpy.zeros(share.shape[:-1], numpy.float32)
    for corner in _corners():
        weight = numpy.where(corner, share, 1 - share).prod(axis=-1)
        total += weight * _random(cell + corner, seed)
    return total * 2 - 1


def pores(places, size, seed=0):
    """How far each place is from the nearest pore, where pores are about `size`
    meters apart: 0 in a pore, 1 between them."""
    at = numpy.asarray(places, dtype=numpy.float64) / size - 0.5
    cell = numpy.floor(at).astype(numpy.int64)
    share = (at - cell).astype(numpy.float32)
    nearest = numpy.full(share.shape[:-1], 9, numpy.float32)
    for corner in _corners():
        near = cell + corner
        pore = numpy.stack([_random(near, seed + axis) for axis in range(3)], axis=-1) * 0.7 + 0.15
        nearest = numpy.minimum(nearest, ((corner + pore - 0.5 - share) ** 2).sum(axis=-1))
    return numpy.minimum(numpy.sqrt(nearest), 1)


def skin_map(item, kind, pixels=None, size=2048):
    """The picture of `kind` (color, roughness, bump or normal) in the material of
    `item`, made and connected on the first call. `brush` with use="texture" then
    paints on it. `pixels` fills it: an array of rows from the bottom with one value
    or three for each pixel. Returns the picture, whose pixels can be read back."""
    if kind not in MAPS:
        raise ValueError(f"unknown map {kind!r}: use one of {', '.join(MAPS)}")
    if not item.data.uv_layers:
        raise ValueError("unwrap the object first")
    colored, start = MAPS[kind]
    if not item.data.materials:
        item.data.materials.append(bpy.data.materials.new(f"{item.name} skin"))
    material = item.data.materials[0]
    material.use_nodes = True
    tree = material.node_tree
    node = tree.nodes.get(f"DSH {kind}")
    if node is None:
        side = len(pixels) if pixels is not None else size
        # Steps of 8 bits would show in the relief.
        image = bpy.data.images.new(f"{item.name} {kind}", side, side, float_buffer=kind == "bump")
        image.use_half_precision = True
        image.colorspace_settings.name = "sRGB" if colored else "Non-Color"
        fill = start if isinstance(start, tuple) else (start,) * 3
        image.generated_color = (*fill, 1)
        node = tree.nodes.new("ShaderNodeTexImage")
        node.name, node.image = f"DSH {kind}", image
        _connect(tree, kind, node)
    image = node.image
    if pixels is not None:
        side = len(pixels)
        if tuple(image.size) != (side, side):
            image.scale(side, side)
        pixels = numpy.asarray(pixels, dtype=numpy.float32)
        whole = numpy.ones((side, side, 4), dtype=numpy.float32)
        whole[..., :3] = pixels[..., None] if pixels.ndim == 2 else pixels[..., :3]
        image.pixels.foreach_set(_spread(item, whole).ravel())
        image.update()
    if image.is_dirty or not image.packed_file:
        image.pack()
    tree.nodes.active = node
    for index, slot in enumerate(material.texture_paint_images):
        if slot == image:
            material.paint_active_slot = index
    return image


@bpy.app.handlers.persistent
def _keep_pictures(*_):
    """Put painted pictures without a file of their own into the saved file, which
    would otherwise hold none of their pixels."""
    for image in bpy.data.images:
        if image.is_dirty and image.has_data and not image.library and not image.filepath:
            image.pack()


bpy.app.handlers.save_pre.append(_keep_pictures)


def _connect(tree, kind, node):
    shader = next(one for one in tree.nodes if one.type == "BSDF_PRINCIPLED")
    if kind in ("color", "roughness"):
        tree.links.new(node.outputs[0], shader.inputs["Base Color" if kind == "color" else "Roughness"])
        return
    # Bump works on top of the normal map where both are there.
    bump, normal = tree.nodes.get("DSH relief"), tree.nodes.get("DSH normals")
    if kind == "bump":
        bump = tree.nodes.new("ShaderNodeBump")
        bump.name = "DSH relief"
        bump.inputs["Strength"].default_value, bump.inputs["Distance"].default_value = 1, 0.0006
        tree.links.new(node.outputs[0], bump.inputs["Height"])
    else:
        normal = tree.nodes.new("ShaderNodeNormalMap")
        normal.name = "DSH normals"
        tree.links.new(node.outputs[0], normal.inputs["Color"])
    if bump and normal:
        tree.links.new(normal.outputs[0], bump.inputs["Normal"])
    tree.links.new((bump or normal).outputs[0], shader.inputs["Normal"])


def _spread(item, whole):
    """Carry the colors a few pixels past the edges of the layout, so that no seam shows."""
    side = len(whole)
    covered = surface_map(item, side)[2]
    for _ in range(max(2, side // 256)):
        for step, axis in ((1, 0), (-1, 0), (1, 1), (-1, 1)):
            take = ~covered & numpy.roll(covered, step, axis)
            whole[take] = numpy.roll(whole, step, axis)[take]
            covered |= take
    return whole


def bake_detail(item, size=2048, reach=0.003):
    """Put the form that only the sculpt of `item` has into its normal map."""
    sculpt = bpy.data.objects.get(item.name + " sculpt")
    if sculpt is None:
        raise ValueError("there is no sculpt: clean_mesh keeps one")
    image = skin_map(item, "normal", size=size)
    scene = bpy.context.scene
    kept = scene.render.engine, sculpt.hide_get(), sculpt.hide_render
    _only(item)
    sculpt.hide_set(False)
    sculpt.hide_render = False
    sculpt.select_set(True)
    try:
        scene.render.engine = "CYCLES"
        scene.cycles.samples = 1
        bpy.ops.object.bake(
            type="NORMAL", use_selected_to_active=True, cage_extrusion=reach, max_ray_distance=reach * 2, margin=max(2, size // 256)
        )
    finally:
        scene.render.engine = kept[0]
        sculpt.hide_set(kept[1])
        sculpt.hide_render = kept[2]
        sculpt.select_set(False)
    image.pack()
    return image
