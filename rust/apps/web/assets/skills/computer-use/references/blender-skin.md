# From a sculpt to a finished human in Blender

A sculpt has hundreds of thousands of uneven faces and one color. This turns it into what a game or a film would use: even faces that follow the form, a flat layout, and maps of color, roughness, relief and fine form. Work on the head of [blender-people.md](blender-people.md) in this order, one call for each step, and look at the pictures after each. The code belongs to the head of that file; move the places with the face you build.

## Clean faces and the layout

Finish all sculpting first. `clean_mesh(item, faces)` keeps the sculpt, hidden, as `Head sculpt` and gives the head quads only. 20,000 to 30,000 faces suit a head, 40,000 to 60,000 a whole body. `unwrap(item, seams)` cuts along lines of places in world space and lays the surface flat. Cut where nobody looks: down the back of the head, around the bottom of the neck, along the inside of arms and legs, around wrists, and along the sides of the feet. It returns how much of the picture is used; above 0.55 is good.

```python
head = clean_mesh(bpy.data.objects["Head"], faces=26000)
back = [(0, .020, .231), (0, .100, .190), (0, .112, .140), (0, .090, .070), (0, .083, 0), (0, .093, -.054)]
neck = [(.05 * math.cos(turn), .038 + .05 * math.sin(turn), -.054) for turn in np.linspace(math.pi / 2, 2.5 * math.pi, 13)]
print("filled", unwrap(head, [back, neck]))
quads = sum(len(face.vertices) == 4 for face in head.data.polygons)
print(len(head.data.polygons), "faces,", quads, "quads")
```

## The maps

`surface_map(item, size)` gives the place in space of every pixel, so a texture is worked out on the real face and not on the flat layout, and no seam shows. `noise(places, size, seed)` makes soft spots of a size in meters, `pores(places, size, seed)` the distance to the nearest pore. `skin_map(item, kind, pixels)` puts the result into the material and connects it; the kinds are `color`, `roughness`, `bump` and `normal`. Colors are those of a picture (sRGB), from 0 to 1.

Skin is never one color. Blood shows in the cheeks, the nose, the ears, the lips and the knuckles; the forehead is more yellow; the lids are darker; a beard zone is cooler and greyer. Keep every tint below a third, because a tint that you can name at first sight is too strong. Pores are large and deep on the nose and the cheeks beside it, and hardly there on lids and lips. The forehead, nose and lower lip shine more than the cheeks.

```python
head = bpy.data.objects["Head"]
size = 2048
places, _, covered = surface_map(head, size)
at = places[covered]
both = np.abs(at) * (1, 0, 0) + at * (0, 1, 1)   # the left half stands for both

def spot(center, reach, soft=1.0):
    """1 within `reach` of `center`, then falling to 0, on both sides of the face."""
    away = np.sqrt((((both - center) / reach) ** 2).sum(axis=1))
    share = np.clip((1 + soft - away) / soft, 0, 1)
    return share * share * (3 - 2 * share)

def line(points, reach, soft):
    points, best = np.array(points, np.float32), np.full(len(both), 9, np.float32)
    for start, end in zip(points, points[1:]):
        along = end - start
        share = np.clip((both - start) @ along / (along @ along), 0, 1)
        best = np.minimum(best, np.linalg.norm(both - start - share[:, None] * along, axis=1))
    return np.clip((reach + soft - best) / soft, 0, 1)

def fill(kind, values):
    pixels = np.zeros((size, size, *values.shape[1:]), np.float32)
    pixels[covered] = np.clip(values, 0, 1)
    skin_map(head, kind, pixels)

lips = np.maximum(line([(0, -.0970, .0545), (.0035, -.0985, .0560), (.0120, -.0945, .0545), (.0220, -.0845, .0518)], .0026, .0016),
                  line([(0, -.0975, .0468), (.0110, -.0935, .0477), (.0205, -.0845, .0506)], .0034, .0016))
nose, cheek = spot((0, -.115, .086), (.014, .020, .012)), spot((.046, -.066, .084), (.016, .022, .016), 1.4)
color = np.ones((len(at), 3), np.float32) * (.80, .62, .52)
for where, tint, much in (
    (cheek, (.80, .42, .36), .26), (nose, (.80, .42, .36), .26), (spot((.085, 0, .11), (.016, .03, .03), .8), (.80, .42, .36), .25),
    (spot((0, -.095, .185), (.055, .05, .025)), (.82, .67, .52), .3), (spot((.033, -.085, .118), (.016, .02, .007)), (.60, .42, .40), .3),
    (spot((.020, -.09, .025), (.035, .05, .016)), (.66, .55, .50), .2), (lips, (.70, .34, .33), .75),
    (spot((.0061, -.1008, .0745), (.0030, .0035, .0035), .5), (.16, .07, .06), .85),   # inside the nostrils
):
    share = (where * much)[:, None]
    color = color * (1 - share) + np.array(tint) * share
color *= (1 + .035 * noise(at, .012, 1) + .030 * noise(at, .004, 2) + .020 * noise(at, .0012, 3))[:, None]
fill("color", color)

open_pores = np.maximum(nose, spot((.024, -.085, .090), (.012, .02, .016), 1.2))
fine, large = np.clip(pores(at, .0011, 7) * 2, 0, 1), np.clip(pores(at, .0019, 11) * 2, 0, 1)
calm = 1 - .8 * lips
relief = .5 - .16 * (1 - fine) * (.5 + .5 * open_pores) * calm - .16 * (1 - large) * open_pores + .08 * noise(at, .0006, 13) + .05 * noise(at, .003, 17)
relief += lips * .12 * noise(both * (1, .2, .2), .0007, 23)      # the upright creases of the lips
fill("bump", relief)
fill("roughness", .54 - .12 * np.maximum(nose, spot((0, -.10, .17), (.03, .04, .02))) - .16 * lips + .06 * noise(at, .002, 19))
bake_detail(head)
skin = head.data.materials[0].node_tree.nodes["Principled BSDF"].inputs
skin["Subsurface Weight"].default_value, skin["Subsurface Scale"].default_value = .25, .005
skin["Subsurface Radius"].default_value = (1, .35, .2)
```

## Painting by hand on the maps

Now paint what makes this face this person. `brush` with `use="texture"` paints on the map that `skin_map(item, kind)` was last called for, straight on the model: freckles and moles as single short strokes, a scar with a light line in `color` and a dark one in `bump`, tired eyes, make-up, stubble as a soft grey, a flush. Many weak strokes look real, one strong stroke does not. On `bump` and `roughness` paint greys: darker is deeper, and darker is shinier.

```python
head = bpy.data.objects["Head"]
skin_map(head, "color")
for where, size, strength in (((.041, -.0760, .0720), .0016, .8), ((-.030, -.0890, .0420), .0013, .7)):
    brush("Paint Hard", [where], size=size, strength=strength, use="texture", item=head, color=(.30, .17, .12), mirror=False)
brush("Paint Soft", [(.022, -.083, .1035), (.033, -.081, .1005), (.043, -.073, .1040)], size=.007, strength=.10, use="texture", item=head, color=(.52, .34, .36))
bpy.ops.object.mode_set(mode="OBJECT")
```

Every `skin_map` picture can be read back, changed with numpy and given again. Save pictures as files with `image.save(filepath=…)` when the person wants to use them elsewhere.

## Eyes

An eye is a white ball with a colored ring that has fibres, a dark rim and a black pupil, under a clear wet layer. Blood colors the white toward the corners. These are made like the skin, from the place of every pixel.

```python
eye, radius = Vector((.0315, -.0700, .1135)), .0122
for side, name in ((1, "Eye left"), (-1, "Eye right")):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=96, ring_count=64, radius=radius, location=(side * eye.x, eye.y, eye.z), rotation=(math.pi / 2, 0, 0))
    ball = bpy.context.object
    ball.name = name
    ball.data.shade_smooth()
    places, _, covered = surface_map(ball, 1024)
    off = (places[covered] - np.array(ball.location)) / radius
    out = np.degrees(np.arctan2(np.hypot(off[:, 0], off[:, 2]), -off[:, 1]))
    around = np.arctan2(off[:, 2], off[:, 0])
    ring = np.stack([np.cos(around), np.sin(around), np.zeros_like(around)], axis=1)
    fibres = noise(ring + (0, 0, 1) * (out / 90)[:, None], .035, 3) * .6 + noise(ring, .012, 4) * .4
    color = np.ones((len(off), 3), np.float32) * (.90, .87, .84)
    color -= np.clip((out - 35) / 50, 0, 1)[:, None] * (.06, .20, .20) * (.7 + .5 * noise(ring, .05, 9))[:, None]
    iris = np.array((.34, .22, .13)) * (1 + .45 * fibres)[:, None] * (1 + .5 * np.clip((18 - out) / 8, 0, 1))[:, None]
    for inside, over in ((np.clip((28.5 - out) / 2, 0, 1), np.array((.10, .07, .05))), (np.clip((26 - out) / 3, 0, 1), iris), (np.clip((11 - out) / 1, 0, 1), np.array((.01, .01, .01)))):
        color = color * (1 - inside[:, None]) + over * inside[:, None]
    pixels = np.zeros((1024, 1024, 3), np.float32)
    pixels[covered] = np.clip(color, 0, 1)
    skin_map(ball, "color", pixels)
    wet = ball.data.materials[0].node_tree.nodes["Principled BSDF"].inputs
    wet["Roughness"].default_value, wet["Coat Weight"].default_value, wet["Coat Roughness"].default_value = .25, 1, .02
```

## Before you call it finished

Look at the face from the front, both sides and three quarters, then close at the eyes, the nose and the mouth with `around`, always with `shading: "material"`. Light it with a large soft light from one side and a weak one from the other; skin lit evenly from the front looks like plastic. A render with Cycles (`scene.render.engine = "CYCLES"`, 64 samples) shows how light passes through ears and nostrils. Then check the whole: even color, a face that is the same on both sides, clean lashes without skin between them, and eyes that are too white are what makes a person look made. Turn the head a little, move one corner of the mouth, or let one brow sit 1 mm higher.
