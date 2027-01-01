# Faces and people in Blender

Read [blender.md](blender.md) first. A head needs four or five calls: the form, strokes, skin and eyes, hair, and corrections after close looks with `around`. What makes a face wrong is nearly always a proportion, so compare `front` and `right` with the numbers below before adding detail.

## Proportions of an adult

A head is about 0.23 m high with the chin at 0, 0.15 m wide without ears and 0.19 to 0.20 m deep.

| Place | Height, as a share of the head |
|---|---|
| Hairline | 0.78 |
| Brows | 0.56 |
| Eyes | 0.50, one eye's width between them, five eye widths across the head |
| Underside of the nose | 0.33, as wide as the space between the eyes |
| Line of the mouth | 0.22, as wide as the space between the pupils at most |
| Ears | from the brows to the underside of the nose, behind the middle of the head's side |

- An eyeball has a radius of 0.012 m, sits behind the brow and the cheekbone, and shows about a third of its width. The upper lid covers the top of the iris and the lower lid touches its bottom.
- From the side, the brow, the lips and the chin lie near one line; only the nose stands out clearly, 0.02 to 0.025 m from the face. The neck leans forward.
- A standing adult is 7.5 heads high. The crotch is at half the height, the knees at a quarter, the wrists at the crotch, and the shoulders are two to three heads wide.
- A child's head has eyes below the middle, a small jaw and a large forehead; a small child is 4 to 5 heads high.

Faces differ on purpose: change width of the jaw, length and bridge of the nose, distance and tilt of the eyes, fullness of the lips and the brow before anything else. Small differences between left and right, made with `mirror=False` strokes at the end, take away the look of a mask.

## The form

Build the head as one object that ends at the neck, so that `detail` can be fine. Put shoulders, hands and clothes into objects of their own. This is a neutral head to change for the person at hand, not a result.

```python
eye, radius = Vector((.0315, -.0700, .1135)), .0122
both = dict(mirror=True)
cut = dict(cut=True)

def form(at, size, smooth=.01, **more):
    return dict(at=at, size=size, smooth=smooth, **more)

def tube(through, size, smooth=.01, **more):
    return dict(shape="tube", through=through, size=size, smooth=smooth, **more)

def across(points):
    """The line from the other side through the middle, which comes first."""
    return [(-x, y, z) for x, y, z in reversed(points) if x > 1e-6] + points

def on_eye(points, above=.0006):
    r = radius + above
    return [(eye.x + x, eye.y - math.sqrt(r * r - x * x - z * z), eye.z + z) for x, z in points]

upper = on_eye([(-.0116, -.0016), (-.0070, .0030), (0, .0050), (.0070, .0036), (.0113, .0003)])
lower = on_eye([(-.0116, -.0016), (-.0060, -.0038), (.0010, -.0046), (.0075, -.0034), (.0113, .0003)])
parts = [
    form((0, .018, .152), (.074, .093, .079)),                          # skull
    form((0, -.030, .140), (.060, .054, .058), .03),                    # forehead
    form((0, -.032, .080), (.050, .050, .060), .035),                   # face
    form((.036, -.014, .060), (.012, .020, .028), .03, **both),         # back of the jaw
    tube([(.0385, -.002, .048), (.031, -.034, .027), (.011, -.060, .0165)], [.008, .009, .010], .028, **both),
    form((0, -.0655, .0190), (.0150, .0125, .0125), .03),               # chin
    form((.020, -.056, .036), (.016, .014, .014), .03, **both),
    form((.045, -.052, .096), (.016, .018, .011), .026, **both),        # cheekbones
    form((.030, -.066, .074), (.017, .012, .019), .022, **both),        # cheeks
    tube([(0, .026, .07), (0, .034, .0), (0, .040, -.06)], [.048, .047, .052], .03),
    form((.0325, -.0930, .1140), (.0185, .0170, .0135), .016, **cut, **both),
    tube([(.0110, -.0835, .1265), (.028, -.0825, .1305), (.0470, -.0655, .1270)], [.0044, .0046, .0030], .02, **both),
    form(tuple(eye), radius + .0016, .007, **both),                     # lids over the eyeball
    form((0, -.083, .098), (.0115, .0140, .0220), .014),                # nose
    tube([(0, -.0850, .1200), (0, -.0965, .1030), (0, -.1050, .0865)], [.0048, .0054, .0068]),
    form((0, -.1060, .0838), (.0078, .0070, .0066), .007),
    form((.0098, -.0955, .0795), (.0062, .0095, .0062), .008, **both),
    tube([(.0062, -.1012, .0715), (.0060, -.1005, .0765)], [.0031, .0024], .003, **cut, **both),
    form((0, -.0790, .0545), (.0275, .0145, .0190), .016),              # round of the teeth
    tube(across([(0, -.0952, .0552), (.0035, -.0960, .0566), (.0120, -.0925, .0549), (.0235, -.0822, .0517)]),
         [.0011, .0034, .0040, .0037, .0040, .0034, .0011], .0045),     # upper lip
    tube(across([(0, -.0940, .0462), (.0110, -.0905, .0472), (.0215, -.0825, .0505)]),
         [.0012, .0046, .0052, .0046, .0012], .005),                    # lower lip
    tube(across([(0, -.0998, .0512), (.0120, -.0960, .0515), (.0240, -.0845, .0514)]),
         [.0003, .0006, .0007, .0006, .0003], .0018, **cut),            # line of the mouth
    tube([(.0042, -.0922, .0605), (.0036, -.0932, .0690)], [.0010, .0007], .005, **both),
    form((.0750, .014, .104), (.0042, .0150, .0270), .008, turn=(-10, 0, -24), **both),   # ears
    form((.0800, .009, .104), (.0050, .0085, .0150), .004, turn=(-10, 0, -24), **cut, **both),
    tube([(.0745, -.0005, .1085), (.0765, .0040, .1235), (.0800, .0155, .1305), (.0828, .0255, .1225),
          (.0815, .0245, .1060), (.0772, .0145, .0900), (.0745, .0060, .0815)],
         [.0016, .0024, .0028, .0029, .0027, .0026, .0042], .0035, **both),
    tube([(.0760, .0010, .1060), (.0770, .0005, .0985)], [.0026, .0022], .004, **both),
    form((0, 0, -.10), (.3, .3, .045), .003, shape="box", **cut),       # flat end of the neck
    form((eye.x - .0002, -.0840, eye.z + .0002), (.0108, .0100, .0046), .0015, **cut, **both),
    form(tuple(eye), radius + .0001, .0004, **cut, **both),             # room for the eyeballs
    tube(upper, [.0007, .0012, .0014, .0013, .0008], .0016, **both),
    tube(lower, [.0007, .0010, .0011, .0010, .0008], .0016, **both),
]
head = organic("Head", parts, detail=.0009)
```

Use `detail=.002` while the proportions still change: it is several times faster.

## Strokes

Strokes give what joined solids lack: folds, hollows, muscle and the small unevenness of skin. Look at `around=[0, -0.07, 0.09, 0.09]` after each group.

```python
head = bpy.data.objects["Head"]
def stroke(kind, points, size, strength, **more):
    brush(kind, points, size=size, strength=strength, item=head, **more)

stroke("Crease Sharp", [(.0225, -.084, .1195), (.0315, -.085, .1218), (.0425, -.075, .1190)], .003, .15, pressure=[.2, 1, .2])   # fold of the lid
stroke("Draw", [(.0225, -.083, .1010), (.033, -.080, .0990), (.043, -.072, .1025)], .006, .05, pressure=[.2, 1, .2], invert=True)
stroke("Crease Sharp", [(.0165, -.094, .0790), (.0225, -.086, .0690), (.0275, -.080, .0580)], .007, .08, pressure=[1, .6, 0])    # nose to mouth
stroke("Draw", [(0, -.0975, .0685), (0, -.0960, .0605)], .0035, .03, invert=True, mirror=False)
stroke("Draw", [(0, -.086, .0370), (.012, -.080, .0375)], .007, .05, pressure=[1, .1], invert=True)                              # under the lip
stroke("Draw", [(.0245, -.083, .0512)], .004, .08, invert=True)                                                                 # corners of the mouth
stroke("Clay", [(.045, .020, .052), (.030, -.006, 0), (.012, -.016, -.045)], .009, .25, pressure=[.2, 1, .8])                    # neck
for height in (.160, .150, .140):
    stroke("Smooth", [(0, -.1, height), (.03, -.09, height), (.055, -.05, height)], .012, .25)
bpy.ops.object.mode_set(mode="OBJECT")
```

## Skin and eyes

Follow [blender-skin.md](blender-skin.md) now: clean faces, the layout, the maps of the skin, painting on them, and the eyes. Hair comes after it, because its roots stand on the finished skin.

## Hair, brows and lashes

Short hair, brows and lashes look right as thin strands on the surface: one curve object for each, with some thousand splines. For long or styled hair, model locks with `organic` tubes and draw strands into them with `Draw Sharp`, or combine both. Hair needs the head's own colour under it where it is thin.

```python
import random
from mathutils.bvhtree import BVHTree

random.seed(3)
head = bpy.data.objects["Head"]
surface = BVHTree.FromObject(head, bpy.context.evaluated_depsgraph_get())
dark = bpy.data.materials.new("Hair")
dark.diffuse_color, dark.use_nodes = (.022, .013, .009, 1), True
dark.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (.022, .013, .009, 1)
dark.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .38

def on_skin(point, above):
    place, normal, _, _ = surface.find_nearest(Vector(point))
    return place + normal * above

def strands(name, lines, width):
    curve = bpy.data.curves.new(name, "CURVE")
    curve.dimensions, curve.bevel_depth, curve.bevel_resolution = "3D", width, 0
    curve.materials.append(dark)
    for line in lines:
        spline = curve.splines.new("POLY")
        spline.points.add(len(line) - 1)
        for index, (point, place) in enumerate(zip(spline.points, line)):
            point.co, point.radius = (*place, 1), 1 - .85 * (index / (len(line) - 1)) ** 2
    bpy.context.scene.collection.objects.link(bpy.data.objects.new(name, curve))

hair = []
while len(hair) < 30000:
    way = Vector([random.gauss(0, 1) for _ in range(3)]).normalized()
    root = on_skin((way.x * .074, .018 + way.y * .093, .152 + way.z * .079), 0)
    hairline = .176 - 1.2 * max(0, abs(root.x) - .040) + random.uniform(-.002, .002)
    if root.y < -.035 and root.z < hairline or root.y < .006 and root.z < .128 or abs(root.x) > .068 and root.z < .136 and root.y < .030:
        continue
    if root.z < .085 + .35 * max(0, .06 - root.y) + random.uniform(-.006, .006):
        continue
    top = min(1, max(0, (root.z - .165) / .04))                        # longer on top
    flow = Vector((3.5 * root.x + random.uniform(-.12, .12), 1, 1.15 * top - .6 + random.uniform(-.1, .1))).normalized()
    steps = [(.012 + .045 * top) * index / 6 for index in range(7)]
    lift = .0018 + .011 * top
    hair.append([on_skin(root + flow * step, lift * math.sin(.47 * index) + .0002 if index else -.0004) for index, step in enumerate(steps)])
strands("Hair", hair, .00021)

brows, lashes = [], []
eye, radius = Vector((.0315, -.0700, .1135)), .0122
for side in (1, -1):
    for _ in range(480):
        share = random.random()                                       # from the nose outward
        height = .1275 + .0046 * math.sin(math.pi * min(1, share * .62 + .12)) - .0045 * max(0, share - .55)
        root = Vector((.0125 + .0345 * share, -.0900 + .022 * share ** 2, height + random.uniform(-.0021, .0021) * (1 - .65 * share)))
        way = Vector((.55 + .45 * share, .1, .75 - share)).normalized() * random.uniform(.0045, .0070)
        line = [on_skin(root + way * step, above) for step, above in ((0, -.0003), (.35, .0006), (.7, .0008), (1, .0006))]
        brows.append([Vector((side * place.x, place.y, place.z)) for place in line])
    for index in range(90):
        x = -.0100 + .0208 * index / 89 + random.uniform(-.0002, .0002)
        z = .0052 - 42 * (x - .001) ** 2
        root = eye + Vector((x, -math.sqrt((radius + .0016) ** 2 - x * x - z * z), z))
        long, out = random.uniform(.0045, .0066), x * 28
        line = [root, root + Vector((out * .3, -.65, .05)) * long, root + Vector((out * .7, -.95, .5)) * long]
        lashes.append([Vector((side * place.x, place.y, place.z)) for place in line])
strands("Brows", brows, .00010)
strands("Lashes", lashes, .00009)
```

## Likeness to a picture

Measure the picture before building: width of the head to its height, height of brows, eyes, nose and mouth, distance and width of the eyes, width of nose, mouth and jaw. Put these numbers into the parts first. Then take the same view at the same size and compare place by place; change parts while a proportion is off, and use strokes only when they agree. Say openly that one picture from the front leaves the profile a guess, and ask for a second one from the side if likeness matters.

## Bodies

Use one `organic` object for the whole body at `detail=.006`, with tubes for limbs, neck and fingers (two or three places and a radius at each) and ellipsoids for ribcage, pelvis, shoulders, seat, calves and breast. Then build muscle and folds with `Clay`, `Clay Strips` and `Crease Sharp`, large to small. Build a hand as an object of its own at `detail=.0012`: palm as a flat box with round edges, four fingers of three parts with the middle one longest, and a thumb that starts at the wrist and turns toward the palm. Set a relaxed pose, with slightly bent arms and fingers, in the parts already.
