"""`organic`, ready by name in the code DSH runs in Blender: joins simple solids into
one mesh with soft transitions, for a body or a head to start from."""

import math

import bpy
import mathutils
import numpy

# Space is divided into bricks of 8 cells each way, as in an OpenVDB grid.
BRICK = 8
CURVE_STEPS = 10
MOST_BRICKS = 3_000_000
MOST_FILLED_BRICKS = 40_000



def _length(vectors):
    return numpy.sqrt(numpy.einsum("...i,...i->...", vectors, vectors))


def _distance(part, points):
    """How far `points` are outside the solid `part`; inside it is negative."""
    shape = part.get("shape", "ellipsoid")
    if shape == "tube":
        nearest = None
        line = _curve(part)
        for before, after in zip(line, line[1:]):
            local, along = points - before[:3], after[:3] - before[:3]
            t = numpy.clip(local @ along / max(float(along @ along), 1e-12), 0, 1)
            own = _length(local - t[..., None] * along) - (before[3] + (after[3] - before[3]) * t)
            nearest = own if nearest is None else numpy.minimum(nearest, own)
        return nearest
    center = numpy.array(part["at"], dtype=numpy.float32)
    local = points - center
    if "turn" in part:
        turn = mathutils.Euler([math.radians(one) for one in part["turn"]]).to_matrix()
        # A row vector times the matrix turns it back.
        local = local @ numpy.array(turn, dtype=numpy.float32)
    size = part["size"]
    size = numpy.array([size] * 3 if numpy.isscalar(size) else size, dtype=numpy.float32)
    if shape == "box":
        edge = min(part.get("round", 0.1 * float(size.min())), float(size.min()))
        over = numpy.abs(local) - (size - edge)
        return _length(numpy.maximum(over, 0)) + numpy.minimum(over.max(axis=-1), 0) - edge
    if shape != "ellipsoid":
        raise ValueError(f"unknown shape {shape!r}: use ellipsoid, tube or box")
    near, steep = _length(local / size), _length(local / size**2)
    return numpy.where(near < 1e-4, -size.min(), near * (near - 1) / numpy.maximum(steep, 1e-9))


def _curve(part):
    """The tube's places with their radius, in a soft curve through those given."""
    places, size = part["through"], part["size"]
    if len(places) < 2:
        raise ValueError("a tube needs two places or more in `through`")
    sizes = [size] * len(places) if numpy.isscalar(size) else size
    if len(sizes) != len(places):
        raise ValueError("a tube's `size` is one radius, or one for each place in `through`")
    line = numpy.array([(*place, radius) for place, radius in zip(places, sizes)], dtype=numpy.float32)
    if len(line) == 2:
        return line
    ends = numpy.concatenate([[2 * line[0] - line[1]], line, [2 * line[-1] - line[-2]]])
    curve = [line[0]]
    for a, b, c, d in zip(ends, ends[1:], ends[2:], ends[3:]):
        for t in numpy.arange(1, CURVE_STEPS + 1) / CURVE_STEPS:
            at = b + 0.5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)))
            # A curve through different radii may swing below zero.
            curve.append(numpy.array([*at[:3], max(at[3], 0)], dtype=numpy.float32))
    return numpy.array(curve, dtype=numpy.float32)


def _reach(part):
    if part.get("shape") == "tube":
        line = _curve(part)
        return (line[:, :3] - line[:, 3:]).min(axis=0), (line[:, :3] + line[:, 3:]).max(axis=0)
    size = part["size"]
    reach = float(size if numpy.isscalar(size) else max(size)) * (1.8 if part.get("shape") == "box" else 1)
    center = numpy.array(part["at"], dtype=numpy.float32)
    return center - reach, center + reach


def organic(name, parts, detail=0.003, smooth=0.01):
    """Join `parts` into one mesh object called `name`, which takes the place of
    an object of that name. `detail` is the size of its faces and `smooth` the
    width of the soft transition between parts, both in meters.

    A part is a dict: `shape` (ellipsoid, box or tube), `at`, and `size`, the half
    sizes along x, y and z or one radius; `turn` is in degrees about x, y and z. A
    tube has `through`, the places it runs through in a soft curve, in place of
    `at`, and its `size` is one radius or one for each place. Every part may have
    its own `smooth`, `cut=True` to take it away from what came before, and
    `mirror=True` for a second one at -x.
    """
    solids = []
    for part in parts:
        solids.append(part)
        if part.get("mirror"):
            other = dict(part)
            if "at" in part:
                other["at"] = (-part["at"][0], *part["at"][1:])
            if "through" in part:
                other["through"] = [(-place[0], *place[1:]) for place in part["through"]]
            if "turn" in part:
                other["turn"] = (part["turn"][0], -part["turn"][1], -part["turn"][2])
            solids.append(other)
    spans = [_reach(part) for part in solids if not part.get("cut")]
    widest = max([smooth, *(part.get("smooth", 0) for part in solids)])
    spans = [_reach(part) for part in solids if not part.get("cut")]
    low = numpy.min([span[0] for span in spans], axis=0) - widest / 4 - 2 * detail
    high = numpy.max([span[1] for span in spans], axis=0) + widest / 4 + 2 * detail
    edge = BRICK * detail
    count = numpy.ceil((high - low) / edge).astype(int)
    if int(count.prod()) > MOST_BRICKS:
        fits = detail * (int(count.prod()) / MOST_BRICKS) ** (1 / 3)
        raise ValueError(f"detail {detail} is too fine for this size; use {fits * 1.02:.5f} or more")
    bricks = numpy.stack(numpy.meshgrid(*map(numpy.arange, count), indexing="ij"), axis=-1).reshape(-1, 3)
    # Only bricks near the surface are worth calculating, and in them only the
    # parts that are near.
    half = edge * 0.87
    field, near = _blend(solids, (low + edge * (bricks + 0.44)).astype(numpy.float32), smooth, None)
    filled = numpy.abs(field) < 2 * half
    if filled.sum() > MOST_FILLED_BRICKS:
        fits = detail * (filled.sum() / MOST_FILLED_BRICKS) ** 0.5
        raise ValueError(f"detail {detail} is too fine for this size; use {fits * 1.02:.5f} or more")
    bricks = bricks[filled]
    cells = numpy.stack(numpy.meshgrid(*[numpy.arange(BRICK)] * 3, indexing="ij"), axis=-1).reshape(-1, 3)
    points = (low + detail * (bricks[:, None] * BRICK + cells)).astype(numpy.float32)
    rows, width = [], numpy.zeros(len(bricks), dtype=numpy.float32)
    for part, own in zip(reversed(solids), reversed(near)):
        # A part counts where it or a later one joins what is there.
        soft, own = part.get("smooth", smooth), own[filled]
        width = numpy.where(own < 1.3 * soft + 3 * half, numpy.maximum(width, soft), width)
        rows.append(own < 1.3 * width + 3 * half)
    field, _ = _blend(solids, points, smooth, rows[::-1])
    return _mesh(name, bricks, field, low, detail)


def _blend(solids, points, smooth, near):
    """The distance of `points` to the joined `solids`, and to each of them alone.
    With `near`, a part counts only for the rows it marks."""
    field, alone = numpy.full(points.shape[:-1], 1e3, dtype=numpy.float32), []
    for index, part in enumerate(solids):
        rows = slice(None) if near is None else near[index]
        own, was = _distance(part, points[rows]), field[rows]
        soft = max(part.get("smooth", smooth), 1e-6)
        if part.get("cut"):
            joint = numpy.maximum(soft - numpy.abs(was + own), 0) / soft
            field[rows] = numpy.maximum(was, -own) + joint * joint * soft / 4
        else:
            joint = numpy.maximum(soft - numpy.abs(was - own), 0) / soft
            field[rows] = numpy.minimum(was, own) - joint * joint * soft / 4
        if near is None:
            alone.append(own)
    return field, alone


def _mesh(name, bricks, field, low, detail):
    import openvdb

    grid = openvdb.FloatGrid(1e3)
    for brick, cells in zip(bricks, field):
        grid.copyFromArray(cells.reshape(BRICK, BRICK, BRICK), ijk=tuple(int(one) * BRICK for one in brick))
    # The inside has no bricks of its own and would count as outside.
    grid.signedFloodFill()
    points, quads = grid.convertToQuads(isovalue=0)
    if not len(quads):
        raise ValueError("these parts leave no solid")
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata((points * detail + low).tolist(), [], quads.tolist())
    mesh.validate()
    mesh.shade_smooth()
    if bpy.context.mode != "OBJECT":
        bpy.ops.object.mode_set(mode="OBJECT")
    item = bpy.data.objects.get(name)
    if item is None or item.type != "MESH":
        item = bpy.data.objects.new(name, mesh)
        bpy.context.scene.collection.objects.link(item)
    else:
        before = item.data
        for material in before.materials:
            mesh.materials.append(material)
        item.data = mesh
        if not before.users:
            bpy.data.meshes.remove(before)
    for other in bpy.context.view_layer.objects:
        other.select_set(other == item)
    bpy.context.view_layer.objects.active = item
    return item
