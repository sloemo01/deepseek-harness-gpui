# Modelling in Blender

The `blender` tool opens a Blender window of its own for the chat and keeps it. Each call runs code in it and returns what it printed, the scene, mesh faults and pictures. The person can watch and work in the same window, so look at the scene before changing it again after a pause.

## Plan, build, check

1. Settle size, parts and the number of calls before the first one. 1 unit is 1 meter; build things in their real size. Front is -Y, up is +Z.
2. Build the large forms first, one object for each part that is separate in reality, with names a person would give them. Check proportions from `front`, `right` and `perspective` before any detail.
3. Add detail in steps of one kind: openings, edges, small parts, materials, light. Look after each step, with `around` for a close look at one place. Correct what is wrong before going on.
4. Read the faults in the answer. Open edges, loose vertices, flat faces or faces that point inward are mistakes unless the object is meant to be open.

A call that runs for minutes blocks Blender for the person. Keep a call under half a minute and start with coarse detail.

## Exact objects

- Write dimensions as named values at the top of the code and derive the rest from them.
- Keep modifiers live instead of applying them: Mirror, Array, Solidify, Bevel (`limit_method="ANGLE"`), Boolean (`solver="EXACT"`), Subdivision Surface. They stay correctable.
- Real edges are never perfectly sharp. A small bevel, 0.5 to 2 mm on hand-sized things, catches the light.
- For turned forms such as cups and bottles, spin a profile; for cables, handles and pipes, use a curve with `bevel_depth`.
- `bpy.ops.object.shade_smooth_by_angle(angle=math.radians(30))` gives smooth faces with clean edges.
- Variables end with the call. Find objects again with `bpy.data.objects["Name"]`, and change them instead of building them anew.

## Soft forms and sculpting

`organic(name, parts, detail, smooth)` joins ellipsoids, boxes and tubes into one closed mesh with soft transitions. Use it for bodies, heads, animals, clothes and rocks. `detail` is the size of a face: start at about 1/60 of the object, finish at about 1/250. Running it again with the same name replaces the mesh and its strokes, so settle the large forms here first.

`brush(kind, points, size, strength, pressure, mirror, invert, smooth, item, use, color, side)` then works on the surface like a pen with pressure:

| Brush | Use |
|---|---|
| `Clay Strips`, `Clay` | build up muscle, bone, folds |
| `Draw`, `Inflate/Deflate` | soft swellings; `invert=True` for hollows |
| `Crease Sharp`, `Crease Polish`, `Draw Sharp` | wrinkles, seams, strands |
| `Grab`, `Snake Hook`, `Elastic Grab` | move a form: the first point takes hold, the last is where it goes |
| `Scrape/Fill`, `Flatten/Contrast`, `Plateau` | planes and hard edges |
| `Smooth` | calm a place; also the best cure for a stroke that went too far |

- A stroke at strength 0.2 over its own length raises the surface by about a fifth of `size`. Start at 0.05 to 0.2 and repeat a stroke instead of pressing harder.
- `size` must be several times `detail`, or the stroke has no faces to shape.
- Take points from the mesh, not from memory: `item.closest_point_on_mesh(point)` gives the surface near a place.
- Work from large to small, from several sides, and smooth between passes. Strokes in a loop with small random changes look more natural than one repeated stroke.
- The same strokes paint: `use="texture"` on an image, `use="vertex"` on a colour attribute, both with `color`, and `use="weight"` for the weights of bones, with brushes such as `Paint Soft`, `Paint Hard` and `Blur`. A wrong name is answered with the names there are.
- For detail finer than the mesh allows, add a Multires modifier and subdivide it, or put it into the material as a bump map.

## By hand in the window

Everything else in Blender works too, by code or by hand. Each menu entry and tool has an operator in `bpy.ops`, and `bpy.ops.wm.tool_set_by_id(name="builtin.knife")` picks a tool of the toolbar. What needs a real pointer, such as combing hair, grease pencil and dragging a gizmo, is done in the same window with the other computer use tools:

1. `pick_brush("Comb", "hair", item)` puts a brush in hand; `hair`, `pencil` and `pencil_sculpt` are the uses that need this. Set its `size`, in pixels on the screen, and its `strength`.
2. Turn the view to face the place, then `print(on_screen(points))`. It gives each point's place in the window in thousandths, or `None` where the view does not show it. `on_screen()` lists where the editors, the toolbar and the panels are, for clicks.
3. Read the window once with `get_window_state`. Then send a `gesture` with `normalized: true`: `down` at the first place, a `move` for every further one and `up` at the last, with `pressure` on each. For many strokes use `draw` with the whole picture as its `canvas` and 1000 as `width` and `height`; the places are the same. Blender takes the pointer only in the foreground, so DSH asks the person first.
4. Look at the result with `views`, which come from the model and not from the screen.

## Working from a picture

Look at the picture first and write down proportions as numbers, such as width to height or the place of each part as a share of the whole. Build to these numbers, take the same view, and compare them one by one. Two views fix depth; with one, say which depths are a guess.

## Materials and light

- Principled BSDF covers almost everything. Set roughness for every material; equal roughness everywhere looks like plastic. Use `Subsurface Weight` for skin, wax and leaves, `Coat Weight` for varnish and wet eyes, `Transmission Weight` for glass.
- Set `material.diffuse_color` as well, which is what `solid` pictures and the viewport show.
- Check with `shading: "material"`. Without lights in the scene the tool lights its own pictures; add lights only if the person wants a rendered picture.

## Files

Save only where the person asked, with `bpy.ops.wm.save_as_mainfile(filepath=...)`. Export with `bpy.ops.wm.obj_export`, `bpy.ops.wm.stl_export` or `bpy.ops.export_scene.gltf` when they name such a format. Say at the end what was made, how large it is, and what is still a guess.
